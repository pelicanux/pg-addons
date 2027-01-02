//! What is downloaded, shared by every game: the ANR packages and the nr-record tools.
use crate::{
    failure::{Failure, Result},
    game::ANR,
};
use std::{
    env, fs, io,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

const CAPTURE: &str = "capture/OptiScaler/custom/nr-record";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Package {
    Anr,
    Recorder,
}

impl Package {
    pub const ALL: [Self; 2] = [Self::Anr, Self::Recorder];

    /// Its folder, and how its newest version is remembered.
    pub fn name(self) -> &'static str {
        match self {
            Self::Anr => "anr-fg",
            Self::Recorder => "nr-record",
        }
    }

    pub fn folder(self, root: &Path) -> PathBuf {
        root.join(self.name())
    }

    pub fn ready(self, root: &Path) -> bool {
        self.complete(&self.folder(root))
    }

    /// Whether the folder has everything that this integration uses.
    pub(crate) fn complete(self, folder: &Path) -> bool {
        match self {
            Self::Anr => {
                folder.join("full/game/dxgi.dll").is_file()
                    && anr_files(folder).join("dlssg/nvngx_dlssg.dll").is_file()
            }
            Self::Recorder => recorder_files(folder).is_some(),
        }
    }

    pub fn version(self, root: &Path) -> Option<String> {
        let version = fs::read_to_string(self.folder(root).join("version.txt")).ok()?;
        Some(version.trim().to_owned()).filter(|version| !version.is_empty())
    }

    pub fn remove(self, root: &Path) -> Result<()> {
        match fs::remove_dir_all(self.folder(root)) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error.into()),
            _ => Ok(()),
        }
    }
}

/// ANR alone, out of its OptiScaler, in this folder of the package.
pub(crate) fn anr_files(package: &Path) -> PathBuf {
    package.join("full/game/OptiScaler/custom").join(ANR)
}

/// The archive may keep its files inside a folder named after the version.
fn recorder_files(folder: &Path) -> Option<PathBuf> {
    let has_capture = |path: &PathBuf| path.join(CAPTURE).join("dlssg/nr_record.ini").is_file();
    let inner = fs::read_dir(folder).ok()?.flatten().map(|own| own.path());
    std::iter::once(folder.to_owned())
        .chain(inner)
        .find(has_capture)
}

/// What nr-record installs in a game.
pub(crate) fn capture_files(root: &Path) -> Result<PathBuf> {
    recorder_files(&Package::Recorder.folder(root))
        .map(|files| files.join(CAPTURE))
        .ok_or(Failure::MissingRecorder)
}

/// Where nr-record keeps the recordings.
pub fn recordings() -> Option<PathBuf> {
    env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/share")))
        .map(|data| data.join("nr-record"))
        .filter(|path| path.is_absolute())
}

pub fn open_viewer(root: &Path) -> Result<()> {
    let files = recorder_files(&Package::Recorder.folder(root)).ok_or(Failure::MissingRecorder)?;
    let viewer = files.join("viewer/renderer");
    if !viewer.is_file() {
        return Err(Failure::MissingViewer);
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut permissions = fs::metadata(&viewer)?.permissions();
        permissions.set_mode(permissions.mode() | 0o755);
        fs::set_permissions(&viewer, permissions)?;
    }
    if let Some(recordings) = recordings() {
        fs::create_dir_all(recordings)?;
    }
    Command::new(&viewer)
        .arg("--captures")
        .current_dir(&files)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    Ok(())
}
