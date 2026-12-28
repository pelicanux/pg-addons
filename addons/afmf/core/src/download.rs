use crate::{
    management,
    releases::{self, Release},
    runtime,
};
use peligames_addon_kit::{managed::Origin, protocol::TransferProgress};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc,
    },
};
const LIMIT: u64 = 32 * 1024 * 1024;
pub type Progress = Arc<dyn Fn(TransferProgress) + Send + Sync>;
struct Stage(PathBuf);
impl Drop for Stage {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn flatten(path: &Path) -> Result<(), String> {
    let entries = fs::read_dir(path)
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;
    if let [entry] = entries.as_slice() {
        if entry.file_type().map_err(|e| e.to_string())?.is_dir() {
            for child in fs::read_dir(entry.path()).map_err(|e| e.to_string())? {
                let child = child.map_err(|e| e.to_string())?;
                fs::rename(child.path(), path.join(child.file_name()))
                    .map_err(|e| e.to_string())?;
            }
            fs::remove_dir(entry.path()).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}
/// Puts the release in use, replacing the files of the same version. Without success, the ones
/// that were there stay.
pub fn install_bytes(root: &Path, release: &Release, bytes: &[u8]) -> Result<(), String> {
    peligames_addon_kit::files::check_directory(root)?;
    releases::verify(release, bytes)?;
    if !releases::compatible(&release.version) {
        return Err("Unsupported AFMF release".into());
    }
    let base = root.join("afmf");
    peligames_addon_kit::files::check_directory(&base)?;
    fs::create_dir_all(&base).map_err(|e| e.to_string())?;
    let _lock = peligames_mod_config::DirectoryLock::acquire(&base)?;
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let stage = Stage(base.join(format!(
        "install-stage-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    )));
    fs::create_dir(&stage.0).map_err(|e| e.to_string())?;
    peligames_archive::unpack_tar_xz(bytes, &stage.0)?;
    flatten(&stage.0)?;
    runtime::validate(&stage.0)?;
    let destination = runtime::location(root, &release.version)?;
    peligames_addon_kit::files::ensure_unmapped(std::slice::from_ref(&destination))?;
    fs::create_dir_all(destination.parent().ok_or("Invalid runtime path")?)
        .map_err(|e| e.to_string())?;
    // Removed at the end, like the stage.
    let previous = Stage(stage.0.with_extension("previous"));
    let replacing = destination.exists();
    if replacing {
        fs::rename(&destination, &previous.0).map_err(|e| e.to_string())?;
    }
    if let Err(error) = fs::rename(&stage.0, &destination) {
        if replacing {
            if let Err(restore) = fs::rename(&previous.0, &destination) {
                let kept = previous.0.display().to_string();
                std::mem::forget(previous);
                return Err(format!(
                    "{error}. The previous files are in {kept}: {restore}"
                ));
            }
        }
        return Err(error.to_string());
    }
    management::publish(root, release)
}
/// The official release to download: `version`, or the newest known one.
pub fn release(root: &Path, version: Option<&str>) -> Result<Release, String> {
    peligames_addon_kit::files::check_directory(root)?;
    let release = if version == Some(runtime::RELEASE.0) {
        releases::builtin()
    } else {
        releases::latest(root)
    };
    if version.is_some_and(|version| version != release.version) {
        return Err("Refresh the AFMF release catalog before downloading this version".into());
    }
    if !releases::valid(&release) || !releases::compatible(&release.version) {
        return Err("Unsupported AFMF release".into());
    }
    Ok(release)
}
/// The release that a stored version came from, to download it again.
pub fn stored_release(root: &Path, version: &str) -> Result<Release, String> {
    let known = release(root, Some(version));
    known.or_else(|error| management::published(root, version).ok_or(error))
}
/// Receives the package without checking or keeping it.
pub async fn fetch(
    origin: &dyn Origin,
    release: &Release,
    progress: &Progress,
) -> Result<Vec<u8>, String> {
    progress(TransferProgress {
        phase: "connecting",
        downloaded: 0,
        total: None,
    });
    let progress = progress.clone();
    let arrived = Arc::new(move |downloaded, total| {
        progress(TransferProgress {
            phase: "downloading",
            downloaded,
            total,
        })
    });
    let file = origin.get(&release.url, LIMIT, arrived).await?;
    Ok(file.content)
}
/// Verifies the received package and puts it in use.
pub async fn store(
    root: PathBuf,
    release: Release,
    bytes: Vec<u8>,
    progress: &Progress,
) -> Result<(), String> {
    let report = |phase| {
        progress(TransferProgress {
            phase,
            downloaded: bytes.len() as u64,
            total: Some(bytes.len() as u64),
        })
    };
    report("verifying");
    releases::verify(&release, &bytes)?;
    report("extracting");
    tokio::task::spawn_blocking(move || install_bytes(&root, &release, &bytes))
        .await
        .map_err(|e| e.to_string())?
}
pub async fn install(
    origin: &dyn Origin,
    root: PathBuf,
    version: Option<String>,
    progress: Progress,
) -> Result<management::State, String> {
    let release = release(&root, version.as_deref())?;
    let bytes = fetch(origin, &release, &progress).await?;
    store(root.clone(), release, bytes, &progress).await?;
    management::state(&root)
}
