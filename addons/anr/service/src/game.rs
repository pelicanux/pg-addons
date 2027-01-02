//! What one game has now, read from its own files, and the change of one setting.
use crate::{
    failure::{Failure, Result},
    ini,
};
use peligames_mod_config::{
    DirectoryLock,
    ini::{self as optiscaler, Sections},
    write_atomic,
};
use serde_json::Value;
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

/// How `OptiScaler.ini` calls each frame generator: the name of its folder in `custom`.
pub const ANR: &str = "Apex Neural Rendering";
/// How ANR was called until FG-V.B20, when it only generated frames.
pub(crate) const OLDER_ANR: &str = "Apex Neural Rendering FG";
pub const RECORDER: &str = "nr-record";
pub const NUKEMS: &str = "Nukems";

pub(crate) const RECEIPT: &str = "nr_fg_install.json";
pub const FORWARD: Setting = Setting::Recorder("forward");
/// ANR, as nr-record finds it from its own folder.
pub const FORWARD_ANR: &str = "..\\..\\Apex Neural Rendering\\dlssg\\nvngx_dlssg.dll";
const OLDER_FORWARD: &str = "..\\..\\Apex Neural Rendering FG\\dlssg\\nvngx_dlssg.dll";
pub const FORWARD_NVIDIA: &str = "nvidia";

const PROFILE: &str = "dlssg/nr_fg.ini";

/// One option and the file where it is kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Setting {
    Anr(&'static str),
    OptiScaler(&'static str, &'static str),
    Recorder(&'static str),
}

impl Setting {
    pub(crate) fn key(self) -> &'static str {
        match self {
            Self::Anr(key) | Self::OptiScaler(_, key) | Self::Recorder(key) => key,
        }
    }

    /// The text of the file with this value.
    pub(crate) fn put(self, text: &str, value: &str) -> String {
        match self {
            Self::Anr(key) | Self::Recorder(key) => ini::put(text, key, value),
            Self::OptiScaler(section, key) => optiscaler::put(text, section, key, Some(value)),
        }
    }
}

pub const FG_INPUT: Setting = Setting::OptiScaler("FrameGen", "FGInput");
pub const FG_PROVIDER: Setting = Setting::OptiScaler("FrameGen", "FGNvngxReplacement");
pub const DISABLE_HUDLESS: Setting = Setting::OptiScaler("FrameGen", "DisableHudless");
pub const UPSCALER: Setting = Setting::OptiScaler("Upscalers", "Dx12Upscaler");
/// ANR brings its own DirectX 12, and only takes sizes that it has a model for.
pub const AGILITY: Setting = Setting::OptiScaler("FSR", "FsrAgilitySDKUpgrade");
pub const SMALLEST: Setting = Setting::OptiScaler("DRS", "DrsMinOverrideEnabled");
pub const LARGEST: Setting = Setting::OptiScaler("DRS", "DrsMaxOverrideEnabled");
pub const OVERLAY_MENU: Setting = Setting::OptiScaler("Menu", "OverlayMenu");

/// Values of `FGInput`.
pub const FG_ON: &str = "nvngxfg";
pub const FG_OFF: &str = "nofg";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Installation {
    /// OptiScaler came with ANR, loaded by the game through this DLL.
    Full { loader: String },
    /// ANR alone, inside an OptiScaler that was already there.
    Addon,
}

#[derive(Clone, Debug)]
pub struct Game {
    pub directory: PathBuf,
    pub installation: Option<Installation>,
    optiscaler: Option<Sections>,
    anr: BTreeMap<String, String>,
    recorder: Option<BTreeMap<String, String>>,
}

impl Game {
    pub fn read(directory: &Path) -> Self {
        let flat = |path: PathBuf| text(&path).map(|text| ini::parse(&text));
        Self {
            directory: directory.into(),
            installation: installation(directory),
            optiscaler: text(&optiscaler_ini(directory)).map(|text| optiscaler::sections(&text)),
            anr: flat(anr_profile(directory)).unwrap_or_default(),
            recorder: flat(recorder_profile(directory)),
        }
    }

    pub fn has_optiscaler(&self) -> bool {
        self.optiscaler.is_some()
    }

    pub fn has_recorder(&self) -> bool {
        self.recorder.is_some()
    }

    /// The value written in the file, if any. ANR has the same name in every version.
    pub fn value(&self, setting: Setting) -> Option<&str> {
        self.written(setting).map(|value| match value {
            OLDER_ANR => ANR,
            OLDER_FORWARD => FORWARD_ANR,
            _ => value,
        })
    }

    fn written(&self, setting: Setting) -> Option<&str> {
        match setting {
            Setting::Anr(key) => self.anr.get(key).map(String::as_str),
            Setting::OptiScaler(section, key) => {
                optiscaler::get(self.optiscaler.as_ref()?, section, key)
            }
            Setting::Recorder(key) => self.recorder.as_ref()?.get(key).map(String::as_str),
        }
    }

    /// OptiScaler takes frame generation from the game. Its default is not to.
    pub fn generating(&self) -> bool {
        self.value(FG_INPUT)
            .is_some_and(|value| value.eq_ignore_ascii_case(FG_ON))
    }

    /// The generator that OptiScaler hands the frames to.
    pub fn provider(&self) -> &str {
        self.value(FG_PROVIDER)
            .filter(|value| !value.is_empty() && !value.eq_ignore_ascii_case("auto"))
            .unwrap_or(NUKEMS)
    }

    /// Without its menu, OptiScaler turns frame generation off.
    pub fn menu(&self) -> bool {
        optiscaler::flag(self.value(OVERLAY_MENU), true)
    }
}

fn text(path: &Path) -> Option<String> {
    let bytes = fs::read(path).ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

pub(crate) fn optiscaler_ini(directory: &Path) -> PathBuf {
    directory.join("OptiScaler.ini")
}

pub(crate) fn full_receipt(directory: &Path) -> PathBuf {
    directory.join("OptiScaler").join(RECEIPT)
}

/// OptiScaler accepts its `custom` folder in either place.
pub(crate) fn anr_folders(directory: &Path) -> [PathBuf; 4] {
    [
        ("OptiScaler/custom", ANR),
        ("custom", ANR),
        ("OptiScaler/custom", OLDER_ANR),
        ("custom", OLDER_ANR),
    ]
    .map(|(custom, name)| directory.join(custom).join(name))
}

fn anr_profile(directory: &Path) -> PathBuf {
    let [own, others @ ..] = anr_folders(directory).map(|folder| folder.join(PROFILE));
    others
        .into_iter()
        .filter(|_| !own.is_file())
        .find(|path| path.is_file())
        .unwrap_or(own)
}

/// Whether the game still has only the ANR that had another name.
fn outdated(directory: &Path) -> bool {
    let [own, other, older @ ..] = anr_folders(directory).map(|folder| folder.is_dir());
    !own && !other && older.contains(&true)
}

/// `value` as the ANR that is in the game is called.
pub(crate) fn called<'a>(directory: &Path, setting: Setting, value: &'a str) -> Result<&'a str> {
    let named = [ANR, FORWARD_ANR].contains(&value);
    match setting {
        _ if !named || !outdated(directory) => Ok(value),
        FG_PROVIDER => Ok(OLDER_ANR),
        FORWARD => Ok(OLDER_FORWARD),
        // It did not do anything else.
        _ => Err(Failure::OlderAnr),
    }
}

pub(crate) fn recorder_folder(directory: &Path) -> PathBuf {
    directory.join("OptiScaler/custom").join(RECORDER)
}

pub(crate) fn recorder_profile(directory: &Path) -> PathBuf {
    recorder_folder(directory).join("dlssg/nr_record.ini")
}

fn installation(directory: &Path) -> Option<Installation> {
    if let Ok(receipt) = fs::read(full_receipt(directory)) {
        let receipt: Value = serde_json::from_slice(&receipt).unwrap_or_default();
        let loader = receipt["proxy"].as_str().unwrap_or("dxgi.dll").into();
        return Some(Installation::Full { loader });
    }
    anr_folders(directory)
        .iter()
        .any(|folder| {
            folder.join(RECEIPT).is_file() || folder.join("dlssg/nvngx_dlssg.dll").is_file()
        })
        .then_some(Installation::Addon)
}

/// Options that nr-record also reads from the file it uses while recording the upscaler.
const RECORDER_SHARED: [&str; 5] = [
    "record_key",
    "capture_key",
    "capture_frames",
    "record_max_seconds",
    "record_free_gb",
];

pub fn save(directory: &Path, setting: Setting, value: &str) -> Result<()> {
    let _lock = DirectoryLock::acquire(directory)?;
    let value = called(directory, setting, value)?;
    let put = |text: &str| setting.put(text, value);
    match setting {
        Setting::Anr(_) => edit(&anr_profile(directory), put),
        Setting::OptiScaler(..) => edit(&optiscaler_ini(directory), put),
        Setting::Recorder(key) => {
            edit(&recorder_profile(directory), put)?;
            let upscaler = recorder_folder(directory).join("dlss/nr_record.ini");
            if RECORDER_SHARED.contains(&key) && upscaler.is_file() {
                edit(&upscaler, put)?;
            }
            Ok(())
        }
    }
}

/// The caller holds the lock of the game.
pub(crate) fn edit(path: &Path, change: impl FnOnce(&str) -> String) -> Result<()> {
    Ok(write_atomic(path, &change(&fs::read_to_string(path)?))?)
}

/// The options of ANR that the person may change, as the official package brings them.
pub(crate) const DEFAULTS: [(&str, &str); 4] = [
    ("path", "auto"),
    ("max_generated", "5"),
    ("scene_cut", "1"),
    ("nits_per_unit", "80"),
];

/// Puts them back. The rest of the game stays.
pub fn restore_defaults(directory: &Path) -> Result<()> {
    let directory = fs::canonicalize(directory)?;
    let _lock = DirectoryLock::acquire(&directory)?;
    if installation(&directory).is_none() {
        return Err(Failure::NotInstalled);
    }
    let path = anr_profile(&directory);
    if fs::canonicalize(&path)? != path {
        return Err(Failure::Files("nr_fg.ini is redirected".into()));
    }
    edit(&path, |text| {
        DEFAULTS.iter().fold(text.to_owned(), |text, (key, value)| {
            ini::put(&text, key, value)
        })
    })
}
