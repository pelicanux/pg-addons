//! Official packages: finds the newest release, downloads it and replaces the stored one.
use crate::{
    component::Package,
    failure::{Failure, Result},
    origin::{Asset, Origin, Release},
};
use peligames_addon_kit::{managed::Versions, protocol::TransferProgress};
use std::{
    fs,
    io::{self, Cursor},
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
};

/// More than this is not one of the packages, which grow with each version.
const MOST: u64 = 512 * 1024 * 1024;

pub type Progress = Arc<dyn Fn(TransferProgress) + Send + Sync>;

struct Offer {
    version: String,
    url: String,
    size: u64,
}

/// Every release that has what the package needs, newest first.
fn offers(package: Package, releases: &[Release]) -> impl Iterator<Item = Offer> {
    let offer = |asset: &Asset, version: &str| Offer {
        version: version.to_owned(),
        url: asset.browser_download_url.clone(),
        size: asset.size,
    };
    releases
        .iter()
        .filter(|release| !release.draft)
        .filter_map(move |release| match package {
            // It has everything that the one without OptiScaler has.
            Package::Anr => {
                let asset = release.asset(|name| name.ends_with("-optiscaler-full.zip"))?;
                Some(offer(asset, &release.tag_name))
            }
            Package::Recorder => {
                let version = |name: &str| {
                    let version = name.strip_prefix("nr-record-")?;
                    version.strip_suffix("-linux.tar.gz").map(str::to_owned)
                };
                let asset = release.asset(|name| version(name).is_some())?;
                Some(offer(asset, &version(&asset.name)?))
            }
        })
}

/// Asks for the newest version of each package and remembers the answer.
pub async fn check(origin: &dyn Origin, root: &Path) -> Result<()> {
    let releases = origin.releases().await?;
    remember(root, &releases)
}

fn remember(root: &Path, releases: &[Release]) -> Result<()> {
    let latest = Package::ALL.into_iter().filter_map(|package| {
        let newest = offers(package, releases).next()?;
        Some((package.name().to_owned(), newest.version))
    });
    Ok(Versions::answered(latest).save(&versions_file(root))?)
}

pub fn versions(root: &Path) -> Option<Versions> {
    Versions::read(&versions_file(root))
}

fn versions_file(root: &Path) -> PathBuf {
    root.join("latest-versions.json")
}

/// Which version to download.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Wanted {
    Newest,
    /// The one that is stored, or the newest when the project no longer publishes it.
    Stored,
}

/// A package that arrived whole, in memory.
pub struct Fetched {
    package: Package,
    version: String,
    archive: Vec<u8>,
}

/// Leaves nothing behind when it is dropped before the end.
pub async fn fetch(
    origin: &dyn Origin,
    root: &Path,
    package: Package,
    wanted: Wanted,
    progress: &Progress,
) -> Result<Fetched> {
    notify(progress, "connecting", 0, None);
    let releases = origin.releases().await?;
    // The download matters more than remembering which versions there are.
    let _ = remember(root, &releases);
    let stored = package.version(root).filter(|_| wanted == Wanted::Stored);
    let same = offers(package, &releases).find(|offer| Some(&offer.version) == stored.as_ref());
    let offer = same
        .or_else(|| offers(package, &releases).next())
        .ok_or(Failure::NoRelease)?;

    let total = Some(offer.size).filter(|size| *size > 0);
    let received = AtomicU64::new(0);
    notify(progress, "downloading", 0, total);
    let arrived = {
        let progress = progress.clone();
        Arc::new(move |size| {
            let received = received.fetch_add(size, Ordering::Relaxed) + size;
            notify(&progress, "downloading", received, total);
        })
    };
    let archive = origin.file(offer.url, MOST, arrived).await?;
    Ok(Fetched {
        package,
        version: offer.version,
        archive,
    })
}

impl Fetched {
    pub fn store(self, root: &Path, progress: &Progress) -> Result<()> {
        notify(progress, "extracting", 0, None);
        store(root, self.package, &self.version, &self.archive)
    }
}

/// The stored package is replaced only by a complete one.
fn store(root: &Path, package: Package, version: &str, archive: &[u8]) -> Result<()> {
    let target = package.folder(root);
    let stage = target.with_extension("staging");
    let clear = || match fs::remove_dir_all(&stage) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    };
    clear()?;
    fs::create_dir_all(&stage)?;
    let prepared = match package {
        Package::Anr => unzip(archive, &stage.join("full")),
        Package::Recorder => {
            peligames_archive::unpack_tar_gz(archive, &stage).map_err(Failure::Package)
        }
    };
    let prepared = prepared
        .and_then(|()| {
            if package.complete(&stage) {
                Ok(fs::write(stage.join("version.txt"), version)?)
            } else {
                Err(Failure::Package("incomplete package".into()))
            }
        })
        .and_then(|()| package.remove(root))
        .and_then(|()| Ok(fs::rename(&stage, &target)?));
    if prepared.is_err() {
        let _ = clear();
    }
    prepared
}

fn unzip(bytes: &[u8], folder: &Path) -> Result<()> {
    let package = |error: zip::result::ZipError| Failure::Package(error.to_string());
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).map_err(package)?;
    fs::create_dir_all(folder)?;
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).map_err(package)?;
        let path = entry
            .enclosed_name()
            .map(|name| folder.join(name))
            .ok_or_else(|| Failure::Package("unsafe path in the archive".into()))?;
        if entry.is_dir() {
            fs::create_dir_all(&path)?;
            continue;
        }
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        io::copy(&mut entry, &mut fs::File::create(&path)?)?;
    }
    Ok(())
}

fn notify(progress: &Progress, phase: &'static str, downloaded: u64, total: Option<u64>) {
    progress(TransferProgress {
        phase,
        downloaded,
        total,
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::{Fixture, PACKAGE, zip};

    fn releases(json: serde_json::Value) -> Vec<Release> {
        serde_json::from_value(json).unwrap()
    }

    fn release(tag: &str, draft: bool, names: &[&str]) -> serde_json::Value {
        let assets: Vec<_> = names
            .iter()
            .map(|name| serde_json::json!({"name": name, "browser_download_url": format!("https://example.com/{name}")}))
            .collect();
        serde_json::json!({"tag_name": tag, "draft": draft, "assets": assets})
    }

    #[test]
    fn the_newest_release_with_the_package_is_offered() {
        let list = releases(serde_json::json!([
            release(
                "draft",
                true,
                &["d-optiscaler-full.zip", "nr-record-9-linux.tar.gz"]
            ),
            release("partial", false, &["p-optiscaler-addon.zip"]),
            release(
                "good",
                false,
                &["g-standalone.zip", "g-optiscaler-full.zip"]
            ),
            release(
                "tools",
                false,
                &["nr-record-1.2-windows.zip", "nr-record-1.2-linux.tar.gz"]
            ),
        ]));
        let newest = |package, list| offers(package, list).next();
        let anr = newest(Package::Anr, &list).unwrap();
        assert_eq!(anr.version, "good");
        assert!(anr.url.ends_with("/g-optiscaler-full.zip"));
        assert_eq!(newest(Package::Recorder, &list).unwrap().version, "1.2");
        assert!(newest(Package::Anr, &list[..2]).is_none());
    }

    #[test]
    fn an_incomplete_package_does_not_replace_the_stored_one() {
        let files = Fixture::new();
        files.anr();
        let refused = store(&files.root, Package::Anr, "2", &zip(&["game/dxgi.dll"]));
        assert!(matches!(refused, Err(Failure::Package(_))));
        assert_eq!(Package::Anr.version(&files.root).as_deref(), Some("FG-V.1"));
        assert!(Package::Anr.ready(&files.root));

        store(&files.root, Package::Anr, "2", &zip(&PACKAGE)).unwrap();
        assert_eq!(Package::Anr.version(&files.root).as_deref(), Some("2"));
        assert!(!files.root.join("anr-fg.staging").exists());
    }
}
