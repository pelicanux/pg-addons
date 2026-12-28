//! File helpers of the add-on kit, with the refusals a person can solve as failure codes.
use crate::Failure;
use peligames_addon_kit::files;
use peligames_mod_config::DirectoryLock;
use std::{
    fs,
    path::{Path, PathBuf},
};

pub fn check_directory(path: &Path) -> Result<(), String> {
    files::check_directory(path).map_err(|error| folder_failure(path, error))
}

pub(crate) fn safe_directory(path: &Path) -> Result<(), String> {
    files::safe_directory(path, true).map_err(|error| folder_failure(path, error))
}

/// Something that is not a real folder stands where one of the path should be.
fn folder_failure(path: &Path, error: String) -> String {
    let replaced = path
        .ancestors()
        .any(|part| fs::symlink_metadata(part).is_ok_and(|found| !found.is_dir()));
    if replaced {
        Failure::Folder.into()
    } else {
        error
    }
}

/// Waits a little for another PeliGames process that is writing in the component folder.
pub(crate) fn lock(storage: &Path) -> Result<DirectoryLock, String> {
    DirectoryLock::acquire(storage).map_err(|error| {
        if error.contains("another process") {
            Failure::Busy.into()
        } else {
            error
        }
    })
}

/// A runtime that a game has loaded must stay where it is.
pub fn ensure_unloaded(paths: &[PathBuf]) -> Result<(), String> {
    files::ensure_unmapped(paths).map_err(|_| Failure::Loaded.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_replaced_folder_and_a_busy_one_are_known_failures() {
        let root =
            std::env::temp_dir().join(format!("peligames-mako-files-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(root.join("real")).unwrap();
        std::os::unix::fs::symlink(root.join("real"), root.join("link")).unwrap();
        for result in [
            check_directory(&root.join("link/inside")),
            safe_directory(&root.join("link")),
        ] {
            assert_eq!(result.unwrap_err(), Failure::Folder.code());
        }
        check_directory(&root.join("real/missing")).unwrap();
        let held = lock(&root).unwrap();
        assert_eq!(lock(&root).err().unwrap(), Failure::Busy.code());
        drop(held);
        lock(&root).unwrap();
        fs::remove_dir_all(root).unwrap();
    }
}
