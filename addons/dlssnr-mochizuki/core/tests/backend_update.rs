//! What an update removes and what it must never touch.
use peligames_dlssnr_mochizuki::runtime;
use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
};

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Self {
        let root =
            std::env::temp_dir().join(format!("peligames-mochi-update-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(root.join("managed")).unwrap();
        Self(root)
    }

    fn root(&self) -> PathBuf {
        self.0.join("managed")
    }

    fn installed(&self) -> PathBuf {
        self.root().join("rdna4")
    }

    /// Import a synthetic release with these extra files.
    fn update(&self, name: &str, files: &[&str]) -> Result<(), String> {
        let source = self.0.join(name);
        for file in [
            "install.sh",
            "model-tools/extract_model.sh",
            "dlssnr-amd/shaders/a.spv",
        ]
        .iter()
        .chain(files)
        {
            write(&source.join("64").join(file), name);
        }
        runtime::import(&self.root(), &source).map(|_| ())
    }

    fn has(&self, file: &str) -> bool {
        self.installed().join(file).is_file()
    }

    /// Every file with its content.
    fn snapshot(&self) -> Vec<(PathBuf, String)> {
        let mut files = Vec::new();
        let mut folders = vec![self.installed()];
        while let Some(folder) = folders.pop() {
            for entry in fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    folders.push(path);
                } else {
                    let content = fs::read_to_string(&path).unwrap();
                    files.push((path, content));
                }
            }
        }
        files.sort();
        files
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn write(path: &Path, content: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, content).unwrap();
}

const USER: [&str; 5] = [
    "64/dlssnr-amd/dlssnr.bin",
    "64/dlssnr-amd/dlssnr-small.bin",
    "64/dlssnr-amd/CC_SMALL_FP8.bin",
    "64/nvngx_dlssnr.dll",
    "64/notes/mine.txt",
];

#[test]
fn an_update_drops_only_what_the_old_package_brought() {
    let f = Fixture::new();
    f.update(
        "first",
        &[
            "experimental/old.delta",
            "optiscaler/old.dll",
            "dlssnr-amd/int4/old.bin",
        ],
    )
    .unwrap();
    for file in USER {
        write(&f.installed().join(file), "user");
    }
    write(&f.installed().join("32/install.sh"), "other architecture");
    write(&f.root().join("lumenite/LumeniteFX.zip"), "cache");
    write(&f.root().join("logs/saved.tar.gz"), "logs");

    f.update("second", &["CC_SMALL_FP8_OPTIMIZED/new.delta"])
        .unwrap();
    for old in [
        "64/experimental/old.delta",
        "64/optiscaler/old.dll",
        "64/dlssnr-amd/int4/old.bin",
    ] {
        assert!(!f.has(old), "{old}");
    }
    assert!(!f.installed().join("64/experimental").exists());
    assert!(f.has("64/CC_SMALL_FP8_OPTIMIZED/new.delta"));
    assert!(f.has("32/install.sh"));
    for file in USER {
        assert_eq!(
            fs::read_to_string(f.installed().join(file)).unwrap(),
            "user",
            "{file}"
        );
    }
    assert!(f.root().join("lumenite/LumeniteFX.zip").is_file());
    assert!(f.root().join("logs/saved.tar.gz").is_file());
    let script = fs::read_to_string(f.installed().join("64/install.sh")).unwrap();
    assert_eq!(script, "second");
}

#[test]
fn a_backend_without_a_record_loses_leftovers_but_no_possible_user_file() {
    let f = Fixture::new();
    f.update("first", &["experimental/old.delta", "optiscaler/old.dll"])
        .unwrap();
    fs::remove_file(f.installed().join("package-files-64.txt")).unwrap();
    write(&f.installed().join("64/dlssnr-amd/dlssnr.bin"), "user");
    write(&f.installed().join("64/dll/nvidia.zip"), "user");
    f.update("second", &[]).unwrap();
    assert!(!f.has("64/experimental/old.delta"));
    // Unknown origin: a DLL or archive stays rather than risking the user's copy.
    for kept in [
        "64/optiscaler/old.dll",
        "64/dll/nvidia.zip",
        "64/dlssnr-amd/dlssnr.bin",
    ] {
        assert!(f.has(kept), "{kept}");
    }
    assert!(f.has("package-files-64.txt"));
}

#[test]
fn a_failed_update_leaves_the_backend_in_use_complete() {
    let f = Fixture::new();
    f.update("first", &["experimental/old.delta"]).unwrap();
    let model = f.installed().join("64/dlssnr-amd/dlssnr.bin");
    write(&model, "user");
    let before = f.snapshot();

    // The model cannot be carried over, so nothing may be replaced.
    fs::set_permissions(&model, fs::Permissions::from_mode(0o000)).unwrap();
    let readable = fs::read(&model).is_ok();
    if !readable {
        assert!(f.update("second", &[]).is_err());
    }
    fs::set_permissions(&model, fs::Permissions::from_mode(0o644)).unwrap();
    assert_eq!(f.snapshot(), before);

    // A redirected file stops the merge half way.
    let link = f.installed().join("64/nvngx_dlssnr.dll");
    std::os::unix::fs::symlink("/nonexistent", &link).unwrap();
    assert!(f.update("third", &[]).is_err());
    fs::remove_file(link).unwrap();
    assert_eq!(f.snapshot(), before);

    // An incomplete package is refused before anything is merged.
    let source = f.0.join("broken");
    write(&source.join("64/install.sh"), "broken");
    assert!(runtime::import(&f.root(), &source).is_err());
    assert_eq!(f.snapshot(), before);
    let leftovers = fs::read_dir(f.root())
        .unwrap()
        .filter(|entry| entry.as_ref().unwrap().path().is_dir())
        .count();
    assert_eq!(leftovers, 1);
}
