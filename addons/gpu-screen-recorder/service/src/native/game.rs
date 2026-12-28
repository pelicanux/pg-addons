//! Capture settings of the game that the launcher has open.
use super::{refusal::refuse, Text};
use crate::service::Service;
use peligames_addon_kit::{native_ui::Context, protocol::RpcError};
use peligames_gpu_screen_recorder::capture::{self, selection::Selection, CaptureOptions};
use std::path::{Path, PathBuf};

pub(super) struct Game {
    pub(super) key: String,
    pub(super) name: String,
    directory: String,
    executable: String,
    steam_app_id: String,
}

impl Game {
    pub(super) fn from_context(context: &Context) -> Option<Self> {
        let id = context.game_id.clone()?;
        let key = context.app_id.clone().unwrap_or(id);
        let path = |path: &Option<PathBuf>| {
            path.as_ref()
                .map(|path| path.to_string_lossy().into_owned())
                .unwrap_or_default()
        };
        Some(Self {
            name: context
                .game_name
                .clone()
                .filter(|name| !name.is_empty())
                .unwrap_or_else(|| key.clone()),
            directory: path(&context.directory),
            executable: path(&context.executable),
            steam_app_id: steam_app_id(context.launcher.as_deref(), &key),
            key,
        })
    }

    /// Saved settings, or the defaults, with the current identity of the game.
    pub(super) fn options(&self) -> CaptureOptions {
        let saved = capture::saved_settings(&self.key).ok().flatten();
        self.identify(saved.unwrap_or_else(|| self.defaults()))
    }

    fn defaults(&self) -> CaptureOptions {
        CaptureOptions {
            game_key: self.key.clone(),
            game_name: self.name.clone(),
            game_directory: String::new(),
            game_executable: String::new(),
            steam_app_id: String::new(),
            method: "portal".into(),
            monitor: String::new(),
            replay_seconds: 30,
            replay_on_launch: false,
            selection: Selection::default(),
        }
    }

    fn identify(&self, mut options: CaptureOptions) -> CaptureOptions {
        options.game_name = self.name.clone();
        for (saved, current) in [
            (&mut options.game_directory, &self.directory),
            (&mut options.game_executable, &self.executable),
            (&mut options.steam_app_id, &self.steam_app_id),
        ] {
            if !current.is_empty() {
                *saved = current.clone();
            }
        }
        options
    }

    /// Keeps the in-game panel able to recognize this game. An unreadable file is left alone
    /// until the person changes something.
    pub(super) fn sync(&self, service: &Service) {
        let Ok(saved) = capture::saved_settings(&self.key) else {
            return;
        };
        let current = self.identify(saved.clone().unwrap_or_else(|| self.defaults()));
        let written = |options: &CaptureOptions| serde_json::to_value(options).ok();
        let unchanged = saved.as_ref().and_then(written) == written(&current);
        // Recording works without the in-game panel, and its own start reports a real failure.
        let _ = if unchanged {
            service.ensure_bridge()
        } else {
            service.prepare(&current)
        };
    }

    /// Saves one change made in this tab or page. The next capture uses it.
    pub(super) fn change(
        &self,
        service: &Service,
        t: &Text,
        place: &'static str,
        change: impl FnOnce(&mut CaptureOptions),
    ) -> Result<CaptureOptions, RpcError> {
        let mut options = self.options();
        change(&mut options);
        service
            .prepare(&options)
            .map_err(|detail| refuse(service, t, Some(self), place, "settings_failed", detail))?;
        service.native.start.dismiss(service);
        Ok(options)
    }

    pub(super) fn owns(&self, key: Option<&str>) -> bool {
        key == Some(self.key.as_str())
    }

    /// Last recording of the current session, while the file is still there.
    pub(super) fn last_video(&self, status: &capture::CaptureStatus) -> Option<PathBuf> {
        status
            .last_file
            .as_deref()
            .filter(|_| self.owns(status.game_key.as_deref()))
            .map(PathBuf::from)
            .filter(|file| Path::new(file).is_file())
    }
}

/// The launcher identifies Steam games as `Steam:<installation>:<store>:<app>`.
fn steam_app_id(launcher: Option<&str>, key: &str) -> String {
    key.rsplit(':')
        .next()
        .filter(|id| {
            launcher == Some("Steam") && !id.is_empty() && id.bytes().all(|c| c.is_ascii_digit())
        })
        .unwrap_or_default()
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identity_follows_the_launcher_and_only_steam_games_have_an_app_id() {
        let mut context = Context {
            game_id: Some("/games/Hades".into()),
            game_name: Some("Hades".into()),
            launcher: Some("Steam".into()),
            app_id: Some("Steam:native::1145360".into()),
            directory: Some("/games/Hades".into()),
            ..Default::default()
        };
        let game = Game::from_context(&context).unwrap();
        assert_eq!(game.key, "Steam:native::1145360");
        assert_eq!(game.steam_app_id, "1145360");
        context.launcher = Some("Lutris".into());
        context.app_id = Some("Lutris:native::42".into());
        assert_eq!(Game::from_context(&context).unwrap().steam_app_id, "");
        context.app_id = None;
        assert_eq!(Game::from_context(&context).unwrap().key, "/games/Hades");
        context.game_id = None;
        assert!(Game::from_context(&context).is_none());
    }
}
