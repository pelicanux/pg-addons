//! Private copy of the backend package, adapted for one installer run.
use crate::neural_models;
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

pub struct InstallerPackage {
    directory: PathBuf,
    pub script: String,
}

impl InstallerPackage {
    pub fn copy(resources: &Path) -> Result<Self, String> {
        let directory = env::temp_dir().join(format!("dlssnr-installer-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&directory)
            .map_err(|error| format!("Failed to create temporary directory: {error}"))?;
        // From here on the folder is removed however the installation ends.
        let mut package = Self {
            directory,
            script: String::new(),
        };
        let output = Command::new("cp")
            .arg("-r")
            // Copy the contents, not the folder itself.
            .arg(format!("{}/.", resources.display()))
            .arg(&package.directory)
            .output()
            .map_err(|_| "Failed to execute cp command for extraction".to_string())?;
        if !output.status.success() {
            return Err(format!(
                "Failed to extract bundled resources: {}",
                String::from_utf8_lossy(&output.stderr)
            ));
        }
        package.script =
            fs::read_to_string(package.directory.join("install.sh")).unwrap_or_default();
        Ok(package)
    }

    pub fn directory(&self) -> &Path {
        &self.directory
    }

    pub fn models(&self) -> PathBuf {
        self.directory.join("dlssnr-amd")
    }

    /// Stage both model identities; keep the same pair for every game architecture.
    pub fn prepare_models(&self, model: Option<&Path>) -> Result<(), String> {
        if let Some(model) = model {
            neural_models::stage(model, &self.models())?;
        }
        neural_models::prepare_for_backend(&self.models(), &self.script)
    }

    /// Print Python errors when extract_model.sh fails.
    pub fn show_extraction_errors(&self) {
        let path = self.directory.join("model-tools/extract_model.sh");
        if let Ok(content) = fs::read_to_string(&path) {
            let patched = content.replace(
                "echo \"Cannot read nvngx_dlssnr weights",
                "cat \"$work/inspect.err\" >&2\n    echo \"Cannot read nvngx_dlssnr weights",
            );
            let _ = fs::write(&path, patched);
        }
    }
}

impl Drop for InstallerPackage {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.directory);
    }
}

/// `install.sh <game> <route>` without the AppImage variables that break the
/// host's bash and python.
pub fn command(package: &Path, game: &str, route: &str) -> Command {
    let mut command = Command::new("bash");
    if let Ok(original) = env::var("ORIG_LD_LIBRARY_PATH") {
        command.env("LD_LIBRARY_PATH", original);
    } else {
        command.env_remove("LD_LIBRARY_PATH");
    }
    for name in ["APPDIR", "APPIMAGE", "PYTHONHOME", "PYTHONPATH"] {
        command.env_remove(name);
    }
    command
        .current_dir(package)
        .arg("install.sh")
        .arg(game)
        .arg(route);
    command
}
