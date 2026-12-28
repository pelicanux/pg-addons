//! The official backend: finding a release, downloading its packages and putting them in use.
use crate::{
    backend_package::{verify_download, UpdateStage},
    backend_source, runtime,
};
use peligames_addon_kit::{
    files,
    managed::{get_all, Origin},
    protocol::TransferProgress,
};
use std::{path::Path, sync::Arc};

const LIMIT: u64 = 512 * 1024 * 1024;

pub type Progress = Arc<dyn Fn(TransferProgress) + Send + Sync>;

/// Why the backend was not downloaded or installed. What was installed stays.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    Network,
    /// The project did not answer with a release that can be used.
    Releases,
    /// A package is not the one that the project published.
    Checksum,
    /// Unpacking or replacing the files, with the technical reason.
    Install(String),
}

/// The packages of one release, still only in the memory.
pub struct Package {
    pub tag: String,
    archives: Vec<Archive>,
}

struct Archive {
    name: String,
    bits: &'static str,
    content: Vec<u8>,
    sha256: Option<String>,
}

/// The newest release for Linux.
pub async fn latest(origin: &dyn Origin) -> Result<String, Failure> {
    Ok(backend_source::linux_release(origin, None).await?.tag_name)
}

/// Downloads every Linux package of the release `tag`, or of the newest one when `tag` is not
/// given or no longer published. Nothing is written to the disk.
pub async fn fetch(
    origin: &dyn Origin,
    tag: Option<&str>,
    progress: Progress,
) -> Result<Package, Failure> {
    let step = |phase, downloaded, total| TransferProgress {
        phase,
        downloaded,
        total,
    };
    progress(step("connecting", 0, None));
    let release = backend_source::linux_release(origin, tag).await?;
    let assets = release.linux_assets();
    let urls: Vec<_> = assets.iter().map(|(asset, _)| asset.url.as_str()).collect();
    let arrived = Arc::new(move |size, total| progress(step("downloading", size, total)));
    let files = get_all(origin, &urls, LIMIT, arrived).await;
    let files = files.map_err(|_| Failure::Network)?;
    let archives = assets.iter().zip(files);
    let archives = archives.map(|((asset, bits), file)| Archive {
        name: asset.name.clone(),
        bits,
        content: file.content,
        sha256: file.sha256,
    });
    Ok(Package {
        archives: archives.collect(),
        tag: release.tag_name.clone(),
    })
}

/// Verifies every package and only then replaces the installed files.
pub fn install(root: &Path, package: &Package) -> Result<(), Failure> {
    for archive in &package.archives {
        verify_download(&archive.content, archive.sha256.as_deref())
            .map_err(|_| Failure::Checksum)?;
    }
    replace(root, package).map_err(Failure::Install)
}

fn replace(root: &Path, package: &Package) -> Result<(), String> {
    let directory = runtime::directory(root)?;
    files::safe_directory(root, true)?;
    let _lock = peligames_mod_config::DirectoryLock::acquire(root)?;
    let stage = UpdateStage::new(root, "rdna4")?;
    for archive in &package.archives {
        stage.unpack(&archive.name, archive.bits, &archive.content)?;
    }
    stage.publish(&directory, &format!("{}-rdna4", package.tag), || false)
}
