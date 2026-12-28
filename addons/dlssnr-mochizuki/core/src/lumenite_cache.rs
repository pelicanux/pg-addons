//! One verified LumeniteFX download, shared by every installation.
//!
//! install.sh names the LumeniteFX commit it was tested with and downloads it
//! only when its own package folder lacks it. The add-on runs a temporary copy
//! of the package, so the archive is placed there before and collected after.
use peligames_addon_kit::files;
use peligames_mod_config::{write_atomic_bytes, DirectoryLock};
use std::{
    fs, io,
    path::{Path, PathBuf},
};

const LIMIT: u64 = 256 * 1024 * 1024;

pub struct LumeniteCache(PathBuf);

impl LumeniteCache {
    pub fn new(root: &Path) -> Self {
        Self(root.join("lumenite"))
    }

    fn file(&self) -> PathBuf {
        self.0.join("LumeniteFX.zip")
    }

    pub fn size(&self) -> Option<u64> {
        fs::symlink_metadata(self.file())
            .ok()
            .filter(fs::Metadata::is_file)
            .map(|metadata| metadata.len())
    }

    /// Give the installer the saved copy when it is the one it would download.
    pub fn offer(&self, package: &Path, script: &str) -> bool {
        let Some(commit) = wanted(script) else {
            return false;
        };
        let source = self.file();
        let target = download(package, commit);
        files::check_directory(&self.0).is_ok()
            && self.size().is_some()
            && holds(&source, commit)
            && target
                .parent()
                .is_some_and(|folder| fs::create_dir_all(folder).is_ok())
            && fs::copy(&source, &target).is_ok()
    }

    /// Save what the installer downloaded, replacing another or damaged version.
    pub fn keep(&self, package: &Path, script: &str) -> Result<(), String> {
        let Some(commit) = wanted(script) else {
            return Ok(());
        };
        let source = download(package, commit);
        if !source.is_file() || !holds(&source, commit) {
            return Ok(());
        }
        files::safe_directory(&self.0, true)?;
        let _lock = DirectoryLock::acquire(&self.0)?;
        let bytes = fs::read(source).map_err(|error| error.to_string())?;
        write_atomic_bytes(&self.file(), &bytes, 0o644)
    }

    pub fn remove(&self) -> Result<(), String> {
        if self.size().is_none() {
            return Ok(());
        }
        files::safe_directory(&self.0, false)?;
        let _lock = DirectoryLock::acquire(&self.0)?;
        fs::remove_file(self.file()).map_err(|error| error.to_string())
    }
}

fn wanted(script: &str) -> Option<&str> {
    script
        .lines()
        .find_map(|line| line.strip_prefix("lumenite_commit="))
        .map(str::trim)
        .filter(|commit| commit.len() == 40 && commit.bytes().all(|c| c.is_ascii_hexdigit()))
}

/// Where install.sh looks before downloading.
fn download(package: &Path, commit: &str) -> PathBuf {
    package
        .join("lumenite")
        .join(format!("LumeniteFX-{commit}.zip"))
}

/// GitHub writes the commit in the archive comment; reading an entry to its end
/// checks its CRC.
fn holds(path: &Path, commit: &str) -> bool {
    let check = || -> Option<()> {
        let mut archive = zip::ZipArchive::new(fs::File::open(path).ok()?).ok()?;
        if archive.comment() != commit.as_bytes() || archive.is_empty() {
            return None;
        }
        let mut total = 0;
        for index in 0..archive.len() {
            let mut entry = archive.by_index(index).ok()?;
            total += entry.size();
            if total > LIMIT {
                return None;
            }
            io::copy(&mut entry, &mut io::sink()).ok()?;
        }
        Some(())
    };
    check().is_some()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    const COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";
    const OTHER: &str = "89abcdef0123456789abcdef0123456789abcdef";

    struct Fixture(PathBuf);
    impl Fixture {
        fn new() -> Self {
            let root = std::env::temp_dir()
                .join(format!("peligames-mochi-lumenite-{}", uuid::Uuid::new_v4()));
            fs::create_dir(&root).unwrap();
            Self(root)
        }
        fn cache(&self) -> LumeniteCache {
            LumeniteCache::new(&self.0.join("managed"))
        }
        /// A package folder whose installer already downloaded `bytes`.
        fn package(&self, name: &str, commit: &str, bytes: &[u8]) -> PathBuf {
            let package = self.0.join(name);
            let file = download(&package, commit);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, bytes).unwrap();
            package
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn script(commit: &str) -> String {
        format!("lumenite=\"\"\nlumenite_commit={commit}\n")
    }

    fn archive(commit: &str) -> Vec<u8> {
        let mut zip = zip::ZipWriter::new(io::Cursor::new(Vec::new()));
        let stored =
            zip::write::FileOptions::default().compression_method(zip::CompressionMethod::Stored);
        zip.start_file("fixture/Shaders/fixture.fx", stored)
            .unwrap();
        zip.write_all(b"synthetic shader").unwrap();
        zip.set_comment(commit);
        zip.finish().unwrap().into_inner()
    }

    #[test]
    fn a_download_is_reused_until_it_is_removed() {
        let f = Fixture::new();
        let cache = f.cache();
        assert_eq!(cache.size(), None);
        assert!(!cache.offer(&f.0.join("first"), &script(COMMIT)));

        let bytes = archive(COMMIT);
        cache
            .keep(&f.package("first", COMMIT, &bytes), &script(COMMIT))
            .unwrap();
        assert_eq!(cache.size(), Some(bytes.len() as u64));
        let next = f.0.join("next");
        assert!(cache.offer(&next, &script(COMMIT)));
        assert_eq!(fs::read(download(&next, COMMIT)).unwrap(), bytes);

        cache.remove().unwrap();
        cache.remove().unwrap();
        assert_eq!(cache.size(), None);
        assert!(!cache.offer(&f.0.join("last"), &script(COMMIT)));
        // Copies already handed out are untouched.
        assert!(download(&next, COMMIT).is_file());
    }

    #[test]
    fn another_version_or_a_damaged_copy_is_downloaded_again_and_replaced() {
        let f = Fixture::new();
        let cache = f.cache();
        let good = archive(COMMIT);
        let package = f.package("first", COMMIT, &good);
        cache.keep(&package, &script(COMMIT)).unwrap();
        assert!(!cache.offer(&f.0.join("newer"), &script(OTHER)));
        assert!(!cache.offer(&f.0.join("unknown"), "no LumeniteFX here"));

        let mut damaged = good.clone();
        let content = damaged
            .windows(9)
            .position(|window| window == b"synthetic")
            .unwrap();
        damaged[content] ^= 1;
        for broken in [&damaged[..], &good[..good.len() / 2], b"<html>"] {
            fs::write(cache.file(), broken).unwrap();
            assert!(!cache.offer(&f.0.join("next"), &script(COMMIT)));
            assert!(!f.0.join("next").exists());
        }
        cache.keep(&package, &script(COMMIT)).unwrap();
        assert!(cache.offer(&f.0.join("next"), &script(COMMIT)));
    }

    #[test]
    fn an_interrupted_download_does_not_replace_the_saved_copy() {
        let f = Fixture::new();
        let cache = f.cache();
        let good = archive(COMMIT);
        cache
            .keep(&f.package("first", COMMIT, &good), &script(COMMIT))
            .unwrap();
        let partial = f.package("second", COMMIT, &good[..good.len() / 2]);
        cache.keep(&partial, &script(COMMIT)).unwrap();
        cache.keep(&f.0.join("missing"), &script(COMMIT)).unwrap();
        assert_eq!(fs::read(cache.file()).unwrap(), good);
    }

    #[test]
    fn a_redirected_folder_is_never_used() {
        let f = Fixture::new();
        let cache = f.cache();
        let elsewhere = f.0.join("elsewhere");
        fs::create_dir_all(&elsewhere).unwrap();
        fs::create_dir(f.0.join("managed")).unwrap();
        fs::write(elsewhere.join("LumeniteFX.zip"), archive(COMMIT)).unwrap();
        std::os::unix::fs::symlink(&elsewhere, f.0.join("managed/lumenite")).unwrap();
        assert!(!cache.offer(&f.0.join("next"), &script(COMMIT)));
        assert!(cache.remove().is_err());
        assert!(elsewhere.join("LumeniteFX.zip").is_file());
    }
}
