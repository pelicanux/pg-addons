//! What the launcher turned on for a game, such as MangoHud, also when it starts with its mods.
//! The launcher keeps it in the PeliRun profile of the folder of the game.
use super::nexus_local::NexusGame;
use serde::Deserialize;
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    process::Command,
};

/// Takes the place of the program of the game and its arguments.
const MARKER: &str = "__PELIGAMES_COMMAND__";
const VERSION: u32 = 2;
const MAX_BYTES: u64 = 512 * 1024;
const DLLS: &str = "WINEDLLOVERRIDES";

#[derive(Deserialize)]
struct Profile {
    version: u32,
    installation: Option<PathBuf>,
    command: Vec<String>,
    /// `None` takes away what the launcher itself has.
    environment: BTreeMap<String, Option<String>>,
    #[serde(default)]
    extra_args: Vec<String>,
}

/// The command that starts `game` as the launcher and Steam would.
pub(super) fn apply(game: &NexusGame, command: Command) -> Command {
    let mut command = with_options(game, command);
    if game.platform == "native" && std::env::var_os("DISPLAY").is_some() {
        prefer_x11(&mut command);
    }
    command
}

/// Steam opens the native games in X11. Some of them, such as Valheim, choose Wayland when they
/// can and get slow there. Whoever asks for a system in the options of the game keeps it.
fn prefer_x11(command: &mut Command) {
    const DRIVER: &str = "SDL_VIDEODRIVER";
    const WAYLAND: &str = "WAYLAND_DISPLAY";
    let chosen = command.get_envs().any(|(key, value)| value.is_some() && (key == DRIVER || key == WAYLAND))
        || command.get_args().any(|word| word == "-force-wayland");
    if !chosen {
        command.env(DRIVER, "x11").env_remove(WAYLAND);
    }
}

fn with_options(game: &NexusGame, command: Command) -> Command {
    let folder = game.game["directory"].as_str().map(Path::new);
    let found = dirs::data_dir()
        .zip(folder)
        .and_then(|(data, folder)| find(&data.join("pelirun/profiles"), folder));
    match found {
        Some(profile) => profile.wrap(command),
        None => command,
    }
}

fn find(profiles: &Path, folder: &Path) -> Option<Profile> {
    let folder = fs::canonicalize(folder).ok()?;
    fs::read_dir(profiles).ok()?.filter_map(Result::ok).find_map(|entry| {
        let path = entry.path();
        let small = entry.metadata().is_ok_and(|data| data.is_file() && data.len() <= MAX_BYTES);
        if !small || path.extension().is_none_or(|kind| kind != "json") {
            return None;
        }
        let profile: Profile = serde_json::from_slice(&fs::read(path).ok()?).ok()?;
        (profile.version == VERSION
            && profile.installation.as_ref() == Some(&folder)
            && profile.command.iter().filter(|word| *word == MARKER).count() == 1
            && profile.command.first().is_some_and(|word| !word.is_empty()))
        .then_some(profile)
    })
}

impl Profile {
    /// What the mods need wins over the same option of the launcher.
    fn wrap(self, command: Command) -> Command {
        let mut words = Vec::new();
        for word in &self.command {
            if word == MARKER {
                words.push(command.get_program().to_owned());
                words.extend(command.get_args().map(ToOwned::to_owned));
            } else {
                words.push(word.into());
            }
        }
        let mut wrapped = Command::new(&words[0]);
        wrapped.args(&words[1..]).args(&self.extra_args);
        if let Some(folder) = command.get_current_dir() {
            wrapped.current_dir(folder);
        }
        for (key, value) in &self.environment {
            match value {
                Some(value) => wrapped.env(key, value),
                None => wrapped.env_remove(key),
            };
        }
        let mut mods = Command::new("mods");
        for (key, value) in command.get_envs() {
            let own = key.to_str().and_then(|key| self.environment.get(key)).and_then(Option::as_ref);
            match (value, own) {
                // As in the options of a game: those of the mods come after.
                (Some(value), Some(own)) if key == DLLS => {
                    let mut both = std::ffi::OsString::from(format!("{own};"));
                    both.push(value);
                    mods.env(key, both);
                }
                (Some(value), _) => {
                    mods.env(key, value);
                }
                (None, None) => {
                    mods.env_remove(key);
                }
                (None, Some(_)) => {}
            }
        }
        crate::core::launch_environment::apply(&mut wrapped, &mods);
        wrapped
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn value(command: &Command, name: &str) -> Option<Option<String>> {
        let found = command.get_envs().find(|(key, _)| *key == name)?;
        Some(found.1.map(|value| value.to_string_lossy().into_owned()))
    }

    #[test]
    fn a_native_game_opens_in_x11_unless_the_options_choose() {
        let mut command = Command::new("game");
        prefer_x11(&mut command);
        assert_eq!(value(&command, "SDL_VIDEODRIVER"), Some(Some("x11".into())));
        assert_eq!(value(&command, "WAYLAND_DISPLAY"), Some(None));

        let mut command = Command::new("game");
        command.env("SDL_VIDEODRIVER", "wayland");
        prefer_x11(&mut command);
        assert_eq!(value(&command, "SDL_VIDEODRIVER"), Some(Some("wayland".into())));
        assert_eq!(value(&command, "WAYLAND_DISPLAY"), None);

        let mut command = Command::new("game");
        command.arg("-force-wayland");
        prefer_x11(&mut command);
        assert_eq!(command.get_envs().count(), 0);
    }

    #[test]
    fn a_game_with_mods_keeps_the_options_of_the_launcher() {
        let root = std::env::temp_dir().join(format!("nexus-settings-{}", uuid::Uuid::new_v4()));
        let (profiles, folder) = (root.join("profiles"), root.join("Game"));
        fs::create_dir_all(&profiles).unwrap();
        fs::create_dir_all(&folder).unwrap();
        let mut profile = json!({
            "version": 2, "app_id": 0, "id": "game", "installation": root.join("Other"),
            "command": ["/usr/bin/mangohud", MARKER],
            "environment": {
                "MANGOHUD_CONFIGFILE": "/game.conf", "WINEDEBUG": null, "DRI_PRIME": null,
                "WINEDLLOVERRIDES": "dxgi=n,b", "LD_PRELOAD": "mine.so",
            },
            "extra_args": ["-windowed"],
        });
        let save = |profile: &serde_json::Value| {
            fs::write(profiles.join("game.json"), profile.to_string()).unwrap();
        };
        save(&profile);
        fs::write(profiles.join("broken.json"), "{").unwrap();
        assert!(find(&profiles, &folder).is_none(), "the options are of another game");
        profile["installation"] = json!(fs::canonicalize(&folder).unwrap());
        save(&profile);

        let mut command = Command::new("start.sh");
        command.args(["game", "-logFile"]).current_dir(&folder);
        command.env("WINEDEBUG", "-all").env("WINEDLLOVERRIDES", "winhttp=n,b");
        command.env_remove("LD_PRELOAD").env_remove("APPDIR");
        let command = find(&profiles, &folder).unwrap().wrap(command);

        assert_eq!(command.get_program(), "/usr/bin/mangohud");
        let args: Vec<_> = command.get_args().collect();
        assert_eq!(args, ["start.sh", "game", "-logFile", "-windowed"]);
        assert_eq!(command.get_current_dir(), Some(folder.as_path()));
        let text = |text: &str| Some(Some(text.to_string()));
        assert_eq!(value(&command, "MANGOHUD_CONFIGFILE"), text("/game.conf"));
        assert_eq!(value(&command, "WINEDEBUG"), text("-all"), "the mods come first");
        assert_eq!(value(&command, "WINEDLLOVERRIDES"), text("dxgi=n,b;winhttp=n,b"));
        assert_eq!(value(&command, "LD_PRELOAD"), text("mine.so"));
        assert_eq!(value(&command, "DRI_PRIME"), Some(None));
        assert_eq!(value(&command, "APPDIR"), Some(None));
        fs::remove_dir_all(root).unwrap();
    }
}
