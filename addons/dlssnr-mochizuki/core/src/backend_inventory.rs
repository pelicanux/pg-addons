//! What each published package brought, so an update drops only its own old files.
use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
};

/// Paths relative to one architecture's folder.
pub struct Inventory(BTreeSet<PathBuf>);

impl Inventory {
    pub fn of(package: &Path) -> Result<Self, String> {
        let mut files = BTreeSet::new();
        for entry in walkdir::WalkDir::new(package) {
            let entry = entry.map_err(|error| error.to_string())?;
            if !entry.file_type().is_dir() {
                files.insert(relative(entry.path(), package)?);
            }
        }
        Ok(Self(files))
    }

    /// `None` for folders published before inventories existed.
    pub fn read(folder: &Path, bits: &str) -> Option<Self> {
        let text = fs::read_to_string(folder.join(file_name(bits))).ok()?;
        Some(Self(text.lines().map(PathBuf::from).collect()))
    }

    pub fn write(&self, folder: &Path, bits: &str) -> Result<(), String> {
        let text: String = self
            .0
            .iter()
            .map(|path| format!("{}\n", path.display()))
            .collect();
        fs::write(folder.join(file_name(bits)), text).map_err(|error| error.to_string())
    }
}

fn file_name(bits: &str) -> String {
    format!("package-files-{bits}.txt")
}

fn relative(path: &Path, folder: &Path) -> Result<PathBuf, String> {
    path.strip_prefix(folder)
        .map(Path::to_owned)
        .map_err(|error| error.to_string())
}

/// Models live directly in dlssnr-amd/; NVIDIA's DLL never comes in a package.
fn belongs_to_user(path: &Path) -> bool {
    let name = path
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_lowercase();
    name.starts_with("nvngx")
        || (name.ends_with(".bin") && path.parent() == Some(Path::new("dlssnr-amd")))
}

/// Without a record of the old package, a model, DLL or archive could be the user's.
fn could_belong_to_user(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            ["bin", "dll", "zip"]
                .iter()
                .any(|kept| extension.eq_ignore_ascii_case(kept))
        })
}

/// Copy into `output` what an update must keep from `installed`: files the new
/// package does not have and the old one did not bring. Nothing is removed from
/// `installed`, which stays complete until the update is published.
pub fn carry_over(
    installed: &Path,
    recorded: Option<&Inventory>,
    package: &Inventory,
    output: &Path,
) -> Result<(), String> {
    for path in Inventory::of(installed)?.0 {
        let keep = belongs_to_user(&path)
            || match recorded {
                Some(old) => !old.0.contains(&path),
                None => could_belong_to_user(&path),
            };
        if !keep || package.0.contains(&path) {
            continue;
        }
        let source = installed.join(&path);
        if !fs::symlink_metadata(&source).is_ok_and(|metadata| metadata.is_file()) {
            return Err("Linked or special backend files are not supported".into());
        }
        let target = output.join(&path);
        fs::create_dir_all(target.parent().ok_or("Invalid backend file")?)
            .and_then(|()| fs::copy(&source, &target))
            .map_err(|error| format!("{}: {error}", path.display()))?;
    }
    Ok(())
}
