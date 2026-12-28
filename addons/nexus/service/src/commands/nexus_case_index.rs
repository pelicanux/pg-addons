//! Folder listings read once, to find names differing only in letter case
//! without reading a whole folder again for each of a mod's files.
use std::{cell::RefCell, collections::HashMap, fs, path::{Path, PathBuf}};

struct Name { exact: String, file: bool }
type Listing = HashMap<String, Vec<Name>>;

#[derive(Default)]
pub(super) struct CaseIndex(RefCell<HashMap<PathBuf, Listing>>);

impl CaseIndex {
    /// The entry of `folder` spelled like `name` except for letter case, unless `ignored` (path, is a file).
    pub(super) fn conflict(&self, folder: &Path, name: &str, ignored: impl Fn(&Path, bool) -> bool) -> Result<Option<PathBuf>, String> {
        let mut folders = self.0.borrow_mut();
        if !folders.contains_key(folder) { folders.insert(folder.to_path_buf(), list(folder)?); }
        Ok(folders[folder].get(&name.to_ascii_lowercase()).into_iter().flatten()
            .filter(|found| found.exact != name).map(|found| (folder.join(&found.exact), found.file))
            .find(|(path, file)| !ignored(path, *file)).map(|(path, _)| path))
    }
    /// Records that `path` (and its folders) was created or removed.
    pub(super) fn refresh(&self, path: &Path) {
        let mut folders = self.0.borrow_mut();
        for path in path.ancestors() {
            let (Some(parent), Some(name)) = (path.parent(), path.file_name().and_then(|name| name.to_str())) else { break; };
            // Everything above an unread folder may still have been read.
            let Some(listing) = folders.get_mut(parent) else { continue; };
            let names = listing.entry(name.to_ascii_lowercase()).or_default();
            names.retain(|known| known.exact != name);
            if let Ok(meta) = fs::symlink_metadata(path) { names.push(Name { exact: name.into(), file: meta.is_file() }); }
        }
    }
}

fn list(folder: &Path) -> Result<Listing, String> {
    let mut listing = Listing::new();
    if folder.is_dir() {
        for entry in fs::read_dir(folder).map_err(|e| e.to_string())? {
            let entry = entry.map_err(|e| e.to_string())?;
            let exact = entry.file_name().to_string_lossy().into_owned();
            let file = entry.file_type().is_ok_and(|kind| kind.is_file());
            listing.entry(exact.to_ascii_lowercase()).or_default().push(Name { exact, file });
        }
    }
    Ok(listing)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn follows_files_created_and_removed_after_reading() {
        let root = std::env::temp_dir().join(format!("peligames-case-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&root).unwrap();
        let index = CaseIndex::default();
        let conflict = |name: &str| index.conflict(&root, name, |_, _| false).unwrap();
        assert_eq!(conflict("sound"), None);
        fs::create_dir(root.join("Sound")).unwrap();
        fs::write(root.join("Sound/a.fuz"), b"a").unwrap();
        index.refresh(&root.join("Sound/a.fuz"));
        assert_eq!(conflict("sound"), Some(root.join("Sound")));
        assert_eq!(conflict("Sound"), None);
        assert_eq!(index.conflict(&root, "sound", |_, file| !file).unwrap(), None);
        fs::remove_dir_all(root.join("Sound")).unwrap();
        index.refresh(&root.join("Sound/a.fuz"));
        assert_eq!(conflict("sound"), None);
        fs::remove_dir_all(root).unwrap();
    }
}
