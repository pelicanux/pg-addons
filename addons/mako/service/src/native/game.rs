//! The selected game: what the host says about it and what MAKO has saved for it.
use super::draft::{Draft, Drafts};
use peligames_addon_kit::native_ui::{Context, Launch};
use peligames_mako::{self as mako, versions::Installed, Settings};
use std::path::{Path, PathBuf};

pub(super) struct Game {
    pub key: String,
    pub name: String,
    pub running: bool,
    /// MAKO is on for this game.
    pub enabled: bool,
    /// Something of MAKO is saved for this game.
    pub stored: bool,
    pub launch: Launch,
    pub profile: Option<PathBuf>,
    pub saved: Settings,
    /// The version this game uses is on disk.
    pub installed: bool,
    pub versions: Vec<Installed>,
    pub draft: Draft,
}

impl Game {
    /// Nothing when the interface was opened outside a game.
    pub fn inspect(
        drafts: &Drafts,
        root: &Path,
        context: &Context,
    ) -> Result<Option<Self>, String> {
        let identity = [&context.app_id, &context.game_id];
        let Some(key) = identity.into_iter().flatten().find(|id| !id.is_empty()) else {
            return Ok(None);
        };
        let launch = context.launch.clone().unwrap_or_default();
        let selection = launch.selection.as_ref();
        let enabled = selection.is_some_and(|own| own.enabled);
        let profile = selection.and_then(|own| {
            ["profile", "legacy_profile"]
                .into_iter()
                .filter_map(|field| own.data[field].as_str())
                .map(PathBuf::from)
                .find(|script| mako::profiles::read(root, script).is_ok())
        });
        if let Some(profile) = profile.as_deref().filter(|_| !enabled && !context.running) {
            release(drafts, root, key, profile);
        }
        let name = context.game_name.clone().unwrap_or_else(|| "MAKO".into());
        let state = mako::game::inspect(root, key, profile.as_deref())?;
        let stored = selection.is_some()
            || mako::profiles::selected(root, key).map_or(true, |saved| saved.is_some());
        let mut game = Self {
            key: key.clone(),
            name,
            running: context.running,
            enabled,
            stored,
            profile,
            saved: Settings {
                enabled,
                flatpak: launch.flatpak,
                ..state.settings
            },
            installed: state.installed,
            versions: state.versions,
            draft: drafts.read(key),
            launch,
        };
        // A game that is off does not hold on to a version removed since then.
        if !game.enabled && !game.installed {
            if let Some(version) = game.downloaded().map(str::to_owned) {
                game.saved.runtime_version = version;
                game.installed = true;
            }
        }
        Ok(Some(game))
    }

    /// The version that games use from now on, when it is on disk.
    pub fn downloaded(&self) -> Option<&str> {
        self.versions
            .iter()
            .find(|version| version.current)
            .map(|version| version.version.as_str())
    }

    /// The settings on screen, which may still wait for the Lossless.dll.
    pub fn settings(&self) -> &Settings {
        self.draft.pending.as_ref().unwrap_or(&self.saved)
    }

    /// The game opens with MAKO. Flatpak launchers open theirs without the add-on, even when it
    /// was turned on by an older version.
    pub fn active(&self) -> bool {
        self.enabled && !self.launch.flatpak
    }

    /// Downloading would not help a game of a Flatpak launcher.
    pub fn needs_download(&self) -> bool {
        self.launch.supported && !self.enabled && !self.installed && !self.launch.flatpak
    }

    /// The Lossless.dll these settings can use, looking in Steam when none was chosen.
    pub fn find_dll(&self, settings: &Settings) -> Option<String> {
        if mako::lossless_dll(Path::new(&settings.dll)) {
            return Some(settings.dll.clone());
        }
        mako::find_lossless_dll(&self.launch.steam_libraries)
            .map(|path| path.to_string_lossy().into_owned())
    }
}

/// The host turns MAKO off by itself when another frame generator is turned on. The profiles
/// would still hold their runtime, and a choice that was waiting would turn MAKO back on.
fn release(drafts: &Drafts, root: &Path, key: &str, profile: &Path) {
    if mako::profiles::read(root, profile).is_ok_and(|settings| settings.enabled) {
        // Without success the runtime only stays in use until the next view.
        let _ = mako::profiles::retire(root, key, profile);
        drafts.update(key, |draft| draft.pending = None);
    }
}

/// Runtimes before 5 have a single model, which belongs to Lossless Scaling.
pub(super) fn single_model(settings: &Settings) -> bool {
    settings.runtime_version.starts_with("4.")
}
