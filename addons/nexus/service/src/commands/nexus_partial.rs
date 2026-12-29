//! What has arrived of a file, kept on disk so that a download goes on from where it stopped.
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File},
    path::{Path, PathBuf},
};

const FOLDER: &str = "partial";
const ABOUT: &str = "download.json";

/// Public data only: the authorization of a link stays in memory.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(super) struct About {
    pub domain: String,
    pub mod_id: u64,
    pub file_id: u64,
    pub name: String,
    pub total: Option<u64>,
    #[serde(default)]
    pub auto_install: bool,
}

#[derive(Debug)]
pub(super) struct Partial {
    folder: PathBuf,
    pub about: About,
}

fn folder(downloads: &Path, domain: &str, mod_id: u64, file_id: u64) -> PathBuf {
    downloads.join(FOLDER).join(format!("{domain}-{mod_id}-{file_id}"))
}

impl Partial {
    /// The one of this file, with nothing in it unless it is the same package as before.
    pub(super) fn prepare(downloads: &Path, about: About) -> Result<Self, String> {
        let error = |_| "Não foi possível criar a pasta de download.".to_string();
        let folder = folder(downloads, &about.domain, about.mod_id, about.file_id);
        let same = Self::read(&folder)
            .is_some_and(|old| old.about.name == about.name && old.about.total == about.total);
        if !same && folder.exists() {
            fs::remove_dir_all(&folder).map_err(error)?;
        }
        fs::create_dir_all(&folder).map_err(error)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&folder, fs::Permissions::from_mode(0o700)).map_err(error)?;
        }
        let text = serde_json::to_vec(&about).map_err(|error| error.to_string())?;
        fs::write(folder.join(ABOUT), text).map_err(error)?;
        Ok(Self { folder, about })
    }

    fn read(folder: &Path) -> Option<Self> {
        let about: About = serde_json::from_slice(&fs::read(folder.join(ABOUT)).ok()?).ok()?;
        let plain = Path::new(&about.name).file_name().is_some_and(|name| name == about.name.as_str());
        plain.then(|| Self { folder: folder.into(), about })
    }

    /// The downloads that stopped halfway.
    pub(super) fn list(downloads: &Path) -> Vec<Self> {
        let folders = fs::read_dir(downloads.join(FOLDER)).into_iter().flatten().flatten();
        folders.filter_map(|entry| Self::read(&entry.path())).filter(|partial| partial.received() > 0).collect()
    }

    pub(super) fn path(&self) -> PathBuf {
        self.folder.join(&self.about.name)
    }

    pub(super) fn received(&self) -> u64 {
        fs::metadata(self.path()).map_or(0, |data| data.len())
    }

    /// Opens the data for one download at a time, whichever process it belongs to.
    pub(super) fn open(&self) -> Result<File, String> {
        let file = File::options().append(true).create(true).open(self.path())
            .map_err(|_| "Não foi possível salvar o download.")?;
        file.try_lock().map_err(|_| "Este arquivo já está sendo baixado.")?;
        Ok(file)
    }

    pub(super) fn discard(downloads: &Path, domain: &str, mod_id: u64, file_id: u64) {
        let _ = fs::remove_dir_all(folder(downloads, domain, mod_id, file_id));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn data_survives_a_restart_and_is_dropped_with_another_package() {
        let root = std::env::temp_dir().join(format!("nexus-partial-{}", uuid::Uuid::new_v4()));
        let about = About {
            domain: "skyrim".into(), mod_id: 1, file_id: 2, name: "sound.zip".into(), total: Some(10), auto_install: true,
        };
        let partial = Partial::prepare(&root, about.clone()).unwrap();
        assert!(Partial::list(&root).is_empty(), "nothing has arrived");
        let mut file = partial.open().unwrap();
        file.write_all(b"1234").unwrap();
        assert!(partial.open().is_err(), "one download at a time");
        drop(file);
        let kept = Partial::list(&root);
        assert_eq!((kept.len(), &kept[0].about, kept[0].received()), (1, &about, 4));
        assert_eq!(Partial::prepare(&root, about.clone()).unwrap().received(), 4);
        assert_eq!(Partial::prepare(&root, About { total: Some(11), ..about.clone() }).unwrap().received(), 0);
        let outside = About { name: "../outside".into(), ..about };
        fs::write(root.join("partial/skyrim-1-2").join(ABOUT), serde_json::to_vec(&outside).unwrap()).unwrap();
        assert!(Partial::read(&root.join("partial/skyrim-1-2")).is_none());
        Partial::discard(&root, "skyrim", 1, 2);
        assert!(!root.join("partial/skyrim-1-2").exists());
        fs::remove_dir_all(root).unwrap();
    }
}
