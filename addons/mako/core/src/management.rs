use crate::{files, origin, release, validate_runtime_at, versions, Failure};
use peligames_addon_kit::managed::Origin;
use peligames_archive::unpack_tar_xz as unpack;
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};
const LIMIT: u64 = 32 * 1024 * 1024;
pub type Progress = Arc<dyn Fn(InstallProgress) + Send + Sync>;
#[derive(Clone)]
pub struct InstallProgress {
    pub phase: &'static str,
    pub downloaded: u64,
    pub total: Option<u64>,
}
/// The project only publishes packages for this architecture.
pub fn supported_platform() -> bool {
    std::env::consts::ARCH == "x86_64"
}
/// The official release of `version`, which has to be the newest known one, the one that comes
/// with this integration or one that was downloaded before.
pub fn select(storage: &Path, backend: &str, version: &str) -> Result<versions::Release, String> {
    if !supported_platform() {
        return Err(Failure::Platform.into());
    }
    let latest = versions::latest(storage, backend)?;
    let selected = if version == latest.version && version != release(backend)?.0 {
        latest
    } else {
        versions::published(storage, backend, version)?.ok_or(Failure::CatalogChanged)?
    };
    if !versions::compatible(backend, &selected.version) {
        return Err(Failure::HostOutdated.into());
    }
    Ok(selected)
}
/// Receives the package without checking or keeping it.
pub async fn fetch(
    origin: &dyn Origin,
    release: &versions::Release,
    progress: &Progress,
) -> Result<Vec<u8>, String> {
    progress(InstallProgress {
        phase: "connecting",
        downloaded: 0,
        total: None,
    });
    let progress = progress.clone();
    let arrived = move |downloaded, total| {
        progress(InstallProgress {
            phase: "downloading",
            downloaded,
            total,
        })
    };
    let bytes = origin::receive(origin, &release.url, LIMIT, arrived).await?;
    Ok(bytes)
}
/// Verifies the package and puts it in use, replacing the files of the same version. Without
/// success, the ones that were there stay.
pub async fn store(
    storage: PathBuf,
    backend: String,
    mut release: versions::Release,
    bytes: Vec<u8>,
    progress: Progress,
) -> Result<(), String> {
    tokio::task::spawn_blocking(move || {
        let downloaded = bytes.len() as u64;
        let step = |phase| {
            progress(InstallProgress {
                phase,
                downloaded,
                total: Some(downloaded),
            })
        };
        step("verifying");
        let hash = format!("{:x}", Sha256::digest(&bytes));
        if release.hash.as_ref().is_some_and(|known| known != &hash) {
            return Err(Failure::Package.into());
        }
        release.hash = Some(hash);
        step("extracting");
        place(&storage, &backend, &release, &bytes, || step("installing"))
    })
    .await
    .map_err(|e| e.to_string())?
}

const STAGE: &str = ".install-mako-";
const PREVIOUS: &str = ".previous-mako-";

/// Extracts a verified package beside the installed versions and publishes it when complete.
fn place(
    storage: &Path,
    backend: &str,
    release: &versions::Release,
    bytes: &[u8],
    installing: impl Fn(),
) -> Result<(), String> {
    files::safe_directory(storage)?;
    let _lock = files::lock(storage)?;
    clear_interrupted(storage)?;
    let destination = versions::location(storage, backend, &release.version)?;
    files::safe_directory(destination.parent().ok_or(Failure::ComponentFolder)?)?;
    let stage = storage.join(format!("{STAGE}{}", uuid::Uuid::new_v4()));
    fs::create_dir(&stage).map_err(|e| e.to_string())?;
    let result = (|| {
        unpack(bytes, &stage).map_err(|_| Failure::Extract)?;
        validate_runtime_at(&stage, backend).map_err(|_| Failure::Package)?;
        installing();
        for entry in walkdir::WalkDir::new(&stage).contents_first(true) {
            let entry = entry.map_err(|e| e.to_string())?;
            fs::File::open(entry.path())
                .and_then(|f| f.sync_all())
                .map_err(|e| e.to_string())?;
        }
        let previous = storage.join(format!("{PREVIOUS}{}", uuid::Uuid::new_v4()));
        let replacing = destination.exists();
        if replacing {
            files::ensure_unloaded(std::slice::from_ref(&destination))?;
            fs::rename(&destination, &previous).map_err(|e| e.to_string())?;
        }
        if let Err(error) = fs::rename(&stage, &destination) {
            if replacing {
                let _ = fs::rename(&previous, &destination);
            }
            return Err(error.to_string());
        }
        fs::File::open(storage)
            .and_then(|f| f.sync_all())
            .map_err(|e| e.to_string())?;
        versions::publish(storage, backend, release)?;
        if replacing {
            fs::remove_dir_all(&previous).map_err(|e| e.to_string())?;
        }
        Ok(())
    })();
    let _ = fs::remove_dir_all(&stage);
    result
}

/// Removes what an interrupted installation left. Nothing uses these folders: one is an
/// extraction that was not published, the other the files that were replaced.
/// The caller holds the lock of the storage, so no installation is working in them.
fn clear_interrupted(storage: &Path) -> Result<(), String> {
    for entry in fs::read_dir(storage).map_err(|e| e.to_string())?.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        let ours = [STAGE, PREVIOUS].iter().any(|own| name.starts_with(own));
        if ours && entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            // A leftover that stays does not get in the way of the new version.
            let _ = fs::remove_dir_all(entry.path());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const RUNTIME: [&str; 5] = [
        "bin/mako-launch",
        "bin/mako-cli",
        "lib/libmako-render.so",
        "lib32/libmako-render.so",
        "share/mako-render/vulkan/implicit_layer.d/VkLayer_MAKO_render.json",
    ];

    fn storage() -> PathBuf {
        let name = format!("peligames-mako-install-{}", uuid::Uuid::new_v4());
        let root = std::env::temp_dir().join(name);
        fs::create_dir(&root).unwrap();
        root
    }

    fn package(files: &[&str]) -> Vec<u8> {
        let mut archive = tar::Builder::new(xz2::write::XzEncoder::new(Vec::new(), 1));
        for file in files {
            let mut header = tar::Header::new_gnu();
            header.set_size(7);
            header.set_mode(0o700);
            archive
                .append_data(&mut header, file, &b"fixture"[..])
                .unwrap();
        }
        archive.into_inner().unwrap().finish().unwrap()
    }

    fn names(root: &Path) -> Vec<String> {
        let entries = fs::read_dir(root).unwrap().flatten();
        let mut names: Vec<_> = entries
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn an_interrupted_installation_is_cleared_by_the_next_one() {
        let root = storage();
        for leftover in [
            ".install-mako-1/bin",
            ".previous-mako-2",
            "profiles",
            ".install-other",
        ] {
            fs::create_dir_all(root.join(leftover)).unwrap();
        }
        std::os::unix::fs::symlink(root.join("profiles"), root.join(".install-mako-link")).unwrap();
        let release = versions::builtin("mako").unwrap();
        place(&root, "mako", &release, &package(&RUNTIME), || ()).unwrap();
        assert_eq!(
            names(&root),
            [
                ".install-mako-link",
                ".install-other",
                ".peligames-config.lock",
                "mako",
                "profiles"
            ]
        );
        assert!(versions::installed(&root, "mako").unwrap()[0].current);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn versions_that_changed_or_need_a_newer_launcher_are_refused() {
        let root = storage();
        let ask = |version| select(&root, "mako", version).err();
        let code = |failure: Failure| Some(failure.code().to_owned());
        assert_eq!(ask("5.0.9"), code(Failure::CatalogChanged));
        let builtin = versions::builtin("mako").unwrap();
        assert_eq!(ask(&builtin.version), None);
        let newer = serde_json::json!({
            "version": "6.0.0",
            "url": builtin.url.replace(&builtin.version, "6.0.0"),
        });
        let known = serde_json::json!({"checked": 0, "release": newer});
        fs::create_dir(root.join("mako")).unwrap();
        fs::write(root.join("mako/release.json"), known.to_string()).unwrap();
        assert_eq!(ask("6.0.0"), code(Failure::HostOutdated));
        assert_eq!(names(&root.join("mako")), ["release.json"]);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn the_same_version_is_replaced_and_incomplete_files_are_told() {
        let root = storage();
        let release = versions::builtin("mako").unwrap();
        let version = &release.version;
        let put = || place(&root, "mako", &release, &package(&RUNTIME), || ()).unwrap();
        assert!(versions::stored(&root, "mako").unwrap().is_none());
        put();
        let folder = versions::location(&root, "mako", version).unwrap();
        fs::write(folder.join("changed"), "").unwrap();
        put();
        assert!(!folder.join("changed").exists());

        fs::remove_file(folder.join(RUNTIME[0])).unwrap();
        let stored = versions::stored(&root, "mako").unwrap().unwrap();
        assert!(!stored.complete && &stored.version == version);
        assert!(versions::installed(&root, "mako").unwrap().is_empty());
        put();
        assert!(versions::stored(&root, "mako").unwrap().unwrap().complete);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_bad_package_is_refused_without_leaving_files() {
        let root = storage();
        let release = versions::builtin("mako").unwrap();
        let place = |bytes: &[u8]| place(&root, "mako", &release, bytes, || ()).unwrap_err();
        assert_eq!(place(&package(&RUNTIME[1..])), Failure::Package.code());
        assert_eq!(place(b"not an archive"), Failure::Extract.code());
        assert!(!names(&root).iter().any(|name| name.starts_with(STAGE)));
        assert!(versions::installed(&root, "mako").unwrap().is_empty());
        fs::remove_dir_all(root).unwrap();
    }
}
