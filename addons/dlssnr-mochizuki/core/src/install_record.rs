//! What the backend's installer recorded in `dlssnr-amd-install.txt`.
use std::{io::Read, path::Path};

pub const FILE: &str = "dlssnr-amd-install.txt";

/// Paths of the files the installer placed in the game folder. Since
/// 0.1.0-hotfix each line starts with its kind: "F" a file, "D" and "M"
/// folders, "B" a file of the game moved to the backup folder. Earlier
/// packages wrote bare paths.
#[derive(Default)]
pub struct InstallRecord(Vec<String>);

impl InstallRecord {
    pub fn read(directory: &Path) -> Self {
        let mut text = String::new();
        if let Ok(file) = std::fs::File::open(directory.join(FILE)) {
            let _ = file.take(64 * 1024).read_to_string(&mut text);
        }
        Self::parse(&text)
    }

    fn parse(text: &str) -> Self {
        Self(
            text.lines()
                .map(str::trim)
                .filter_map(|line| match line.split_once(' ') {
                    Some(("F", path)) => Some(path),
                    Some(("D" | "M" | "B", _)) => None,
                    _ => Some(line),
                })
                .filter(|path| !path.is_empty() && !path.ends_with('/'))
                .map(str::to_owned)
                .collect(),
        )
    }

    pub fn owns(&self, file: &str) -> bool {
        self.0.iter().any(|path| path == file)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_record_formats_name_only_the_installed_files() {
        for text in [
            "dlssnr-amd-install.txt\ndlssnr-amd/\nwinmm.dll\nread me.txt\n",
            "F dlssnr-amd-install.txt\nD dlssnr-amd\nB dxgi.dll\nB winmm.dll\nF winmm.dll\nM OptiScaler\nF read me.txt\n",
        ] {
            let record = InstallRecord::parse(text);
            for file in ["winmm.dll", "read me.txt", FILE] {
                assert!(record.owns(file), "{file}");
            }
            for other in ["dxgi.dll", "dlssnr-amd", "OptiScaler", "me.txt"] {
                assert!(!record.owns(other), "{other}");
            }
        }
    }
}
