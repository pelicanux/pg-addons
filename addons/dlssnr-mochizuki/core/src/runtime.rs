//! Component lifecycle. The existing rdna4 path is retained; no user files are moved.
use crate::{
    backend_package::UpdateStage,
    neural_models::{self, ORIGINAL},
};
use peligames_addon_kit::files;
use serde::Serialize;
use std::{
    fs,
    path::{Path, PathBuf},
};
/// The version of files that a person imported, which do not say which one they are.
pub const IMPORTED: &str = "local-copy-rdna4";
pub fn directory(root: &Path) -> Result<PathBuf, String> {
    files::check_directory(root)?;
    Ok(root.join("rdna4"))
}
pub fn ready(path: &Path) -> bool {
    path.join("install.sh").is_file()
        && path.join("model-tools/extract_model.sh").is_file()
        && path.join("dlssnr-amd").is_dir()
}
pub fn component(root: &Path, bits: &str) -> Result<PathBuf, String> {
    if !matches!(bits, "32" | "64") {
        return Err("Invalid component architecture".into());
    }
    let dir = directory(root)?.join(bits);
    files::check_directory(&dir)?;
    if !ready(&dir) {
        return Err("Download or import the complete Linux backend first".into());
    }
    Ok(dir)
}
#[derive(Serialize)]
pub struct State {
    pub directory: String,
    pub current: Option<String>,
    pub ready: bool,
    /// Some architecture is there with files missing.
    pub incomplete: bool,
    pub models: bool,
    pub architectures: Vec<String>,
}
pub fn state(root: &Path) -> Result<State, String> {
    let dir = directory(root)?;
    let architectures: Vec<_> = ["64", "32"]
        .into_iter()
        .filter(|bits| ready(&dir.join(bits)))
        .map(str::to_string)
        .collect();
    let models = architectures
        .iter()
        .any(|bits| neural_models::find(&dir.join(bits).join("dlssnr-amd"), ORIGINAL).is_some());
    Ok(State {
        directory: dir.to_string_lossy().into(),
        current: fs::read_to_string(dir.join("version.txt"))
            .ok()
            .map(|s| s.trim().to_owned()),
        ready: !architectures.is_empty(),
        incomplete: ["64", "32"]
            .iter()
            .any(|bits| dir.join(bits).is_dir() && !ready(&dir.join(bits))),
        architectures,
        models,
    })
}
pub fn import(root: &Path, source: &Path) -> Result<State, String> {
    if !source.is_absolute() || !source.is_dir() {
        return Err("Choose the folder containing Linux 32/64 packages".into());
    }
    files::check_directory(source)?;
    files::safe_directory(root, true)?;
    let _lock = peligames_mod_config::DirectoryLock::acquire(root)?;
    let stage = UpdateStage::new(root, "rdna4")?;
    // Feed a directory import through the same transaction as downloaded archives.
    stage.import_directory(source)?;
    stage.publish(&directory(root)?, IMPORTED, || false)?;
    state(root)
}
pub fn remove(root: &Path) -> Result<State, String> {
    let dir = directory(root)?;
    files::ensure_unmapped(std::slice::from_ref(&dir))?;
    if dir.exists() {
        files::safe_directory(&dir, false)?;
        let _lock = peligames_mod_config::DirectoryLock::acquire(root)?;
        fs::remove_dir_all(&dir).map_err(|e| e.to_string())?;
    }
    state(root)
}
pub fn cached_models(root: &Path) -> Vec<(String, PathBuf)> {
    ["64", "32"]
        .into_iter()
        .filter_map(|bits| {
            let directory = component(root, bits).ok()?.join("dlssnr-amd");
            Some((bits.to_string(), neural_models::find(&directory, ORIGINAL)?))
        })
        .collect()
}

pub fn import_models(root: &Path, source: &Path) -> Result<State, String> {
    let first = ["64", "32"]
        .into_iter()
        .find_map(|bits| component(root, bits).ok())
        .ok_or("Download the backend before importing models")?;
    let _lock = peligames_mod_config::DirectoryLock::acquire(&directory(root)?)?;
    neural_models::stage(source, &first.join("dlssnr-amd"))?;
    for bits in ["64", "32"] {
        if let Ok(other) = component(root, bits) {
            if other != first {
                neural_models::cache(&first.join("dlssnr-amd"), &other.join("dlssnr-amd"))?;
            }
        }
    }
    state(root)
}
pub fn extract(root: &Path, dll: &Path) -> Result<State, String> {
    if !dll.is_absolute()
        || !dll.is_file()
        || !dll
            .extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case("dll") || ext.eq_ignore_ascii_case("zip"))
    {
        return Err("Choose the NVIDIA model DLL or ZIP".into());
    }
    let first = ["64", "32"]
        .into_iter()
        .find_map(|bits| component(root, bits).ok())
        .ok_or("Download the backend before extracting models")?;
    let _lock = peligames_mod_config::DirectoryLock::acquire(&directory(root)?)?;
    let game = TemporaryGame::new()?;
    crate::script_runner::execute_standalone_install(
        &first,
        &game.0.to_string_lossy(),
        "reshade-feeder",
        Some(&dll.to_string_lossy().into_owned()),
        None,
        "Insert",
        crate::script_runner::InstallExtras {
            // A 310.8.0 DLL holds only this network; any other one stops the installer.
            model: Some(crate::networks::NeuralModel::Original),
            int4: Some(false),
            renodx: Some(false),
            ..Default::default()
        },
    )?;
    for bits in ["64", "32"] {
        if let Ok(other) = component(root, bits) {
            if other != first {
                neural_models::cache(&first.join("dlssnr-amd"), &other.join("dlssnr-amd"))?;
            }
        }
    }
    state(root)
}
struct TemporaryGame(PathBuf);
impl TemporaryGame {
    fn new() -> Result<Self, String> {
        let dir = std::env::temp_dir().join(format!(
            "peligames-nr-model-extraction-{}",
            uuid::Uuid::new_v4()
        ));
        fs::create_dir(&dir).map_err(|e| e.to_string())?;
        Ok(Self(dir))
    }
}
impl Drop for TemporaryGame {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn local_import_is_transactional_and_download_removal_keeps_game_copies() {
        let dir =
            std::env::temp_dir().join(format!("peligames-mochi-runtime-{}", uuid::Uuid::new_v4()));
        fs::create_dir(&dir).unwrap();
        let source = dir.join("source");
        fs::create_dir_all(source.join("64/model-tools")).unwrap();
        fs::create_dir_all(source.join("64/dlssnr-amd")).unwrap();
        fs::write(source.join("64/install.sh"), "fixture").unwrap();
        fs::write(source.join("64/model-tools/extract_model.sh"), "fixture").unwrap();
        let root = dir.join("managed");
        assert!(import(&root, &source).unwrap().ready);
        let broken = dir.join("broken");
        fs::create_dir(&broken).unwrap();
        assert!(import(&root, &broken).is_err());
        assert!(state(&root).unwrap().ready);
        let game = dir.join("game");
        fs::create_dir(&game).unwrap();
        fs::write(game.join("dxgi.dll"), "keep").unwrap();
        assert!(!remove(&root).unwrap().ready);
        assert_eq!(fs::read_to_string(game.join("dxgi.dll")).unwrap(), "keep");
        fs::remove_dir_all(dir).unwrap();
    }
}
