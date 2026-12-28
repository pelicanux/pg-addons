//! The backend's own log archive, kept in the add-on's folder.
use crate::{installer_package, runtime};
use peligames_addon_kit::files;
use peligames_mod_config::{names, DirectoryLock};
use std::{
    env, fs,
    path::{Path, PathBuf},
    time::Duration,
};

/// Proton logs older than this are not about the problem; same limit as install.sh.
const RECENT: Duration = Duration::from_secs(2 * 24 * 60 * 60);

pub fn supported(script: &str) -> bool {
    script.contains("logs)") && script.contains("$HOME/dlssnr-amd-logs-")
}

pub fn folder(root: &Path) -> PathBuf {
    root.join("logs")
}

/// install.sh writes to and reads from $HOME. Giving it a private one keeps the
/// archive out of the personal folder and other games' Proton logs out of it.
struct Home(PathBuf);

impl Home {
    fn new(folder: &Path, personal: Option<&Path>, app_id: Option<&str>) -> Result<Self, String> {
        let home = Self(names::unique_directory(folder, "collecting")?);
        let log = app_id
            .filter(|id| !id.is_empty() && id.bytes().all(|c| c.is_ascii_digit()))
            .map(|id| format!("steam-{id}.log"));
        if let (Some(name), Some(personal)) = (log, personal) {
            let path = personal.join(&name);
            let recent = fs::metadata(&path).is_ok_and(|metadata| {
                metadata.is_file()
                    && metadata
                        .modified()
                        .is_ok_and(|time| time.elapsed().is_ok_and(|age| age < RECENT))
            });
            if recent {
                std::os::unix::fs::symlink(&path, home.0.join(&name))
                    .map_err(|error| error.to_string())?;
            }
        }
        Ok(home)
    }

    fn archive(&self) -> Option<PathBuf> {
        fs::read_dir(&self.0)
            .ok()?
            .flatten()
            .map(|entry| entry.path())
            .find(|path| path.is_file() && path.to_string_lossy().ends_with(".tar.gz"))
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// The game whose logs are wanted.
pub struct Game<'a> {
    pub directory: &'a Path,
    pub bits: &'a str,
    pub name: &'a str,
    pub app_id: Option<&'a str>,
}

/// Collect the game's logs and return the archive. The game folder is only read.
pub fn collect(root: &Path, game: &Game) -> Result<PathBuf, String> {
    let personal = env::var_os("HOME").map(PathBuf::from);
    collect_from(root, game, personal.as_deref())
}

fn collect_from(root: &Path, game: &Game, personal: Option<&Path>) -> Result<PathBuf, String> {
    if !game.directory.is_absolute() || !game.directory.is_dir() {
        return Err("Choose the existing executable directory".into());
    }
    let component = runtime::component(root, game.bits)?;
    let script =
        fs::read_to_string(component.join("install.sh")).map_err(|error| error.to_string())?;
    if !supported(&script) {
        return Err(
            "Juntar logs exige o backend Mochizuki 0.0.8.3 ou mais recente. Atualize o backend."
                .into(),
        );
    }
    let folder = folder(root);
    files::safe_directory(&folder, true)?;
    let _lock = DirectoryLock::acquire(&folder)?;
    let home = Home::new(&folder, personal, game.app_id)?;
    let output = installer_package::command(&component, &game.directory.to_string_lossy(), "logs")
        .env("HOME", &home.0)
        .output()
        .map_err(|error| format!("Failed to execute bash process: {error}"))?;
    let archive = home
        .archive()
        .filter(|_| output.status.success())
        .ok_or_else(|| {
            format!(
                "Não foi possível juntar os logs:\n{}\n{}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            )
        })?;
    let target = names::dated(&folder, &format!("{} logs", game.name), Some("tar.gz"))?;
    if let Err(error) = fs::rename(&archive, &target) {
        let _ = fs::remove_file(&target);
        return Err(error.to_string());
    }
    Ok(target)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Shaped like the route: reads the game and $HOME, writes one archive to $HOME.
    const SCRIPT: &str = r#"
case "$2" in
    logs)
        [[ -f "$1/fail" ]] && { echo broken; exit 3; }
        list=$(cd "$1" && ls); [[ -e "$HOME" ]] && list="$list $(cd "$HOME" && ls)"
        out="$HOME/dlssnr-amd-logs-20260101-000000.tar.gz"
        echo $list > "$out"; echo "Logs packed: $out"; exit 0;;
esac
"#;

    struct Fixture(PathBuf);
    impl Fixture {
        fn new(script: &str) -> Self {
            let root =
                env::temp_dir().join(format!("peligames-mochi-logs-{}", uuid::Uuid::new_v4()));
            for (file, content) in [
                ("backend/rdna4/64/install.sh", script),
                ("backend/rdna4/64/model-tools/extract_model.sh", ""),
                ("backend/rdna4/64/dlssnr-amd/dlssnr.bin", ""),
                ("game/dlssnr-amd.log", "log"),
                ("home/steam-10.log", "this game"),
                ("home/steam-20.log", "another game"),
            ] {
                let path = root.join(file);
                fs::create_dir_all(path.parent().unwrap()).unwrap();
                fs::write(path, content).unwrap();
            }
            Self(root)
        }
        fn collect(&self, app_id: Option<&str>) -> Result<PathBuf, String> {
            let game = Game {
                directory: &self.0.join("game"),
                bits: "64",
                name: "Meu Jogo: Edição",
                app_id,
            };
            collect_from(&self.0.join("backend"), &game, Some(&self.0.join("home")))
        }
        fn saved(&self) -> Vec<String> {
            let mut names: Vec<_> = fs::read_dir(folder(&self.0.join("backend")))
                .unwrap()
                .map(|entry| entry.unwrap().file_name().into_string().unwrap())
                .filter(|name| !name.starts_with('.'))
                .collect();
            names.sort();
            names
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn the_archive_stays_in_the_managed_folder_with_only_this_game() {
        let f = Fixture::new(SCRIPT);
        let first = f.collect(Some("10")).unwrap();
        let text = fs::read_to_string(&first).unwrap();
        assert!(text.contains("dlssnr-amd.log") && text.contains("steam-10.log"));
        assert!(!text.contains("steam-20.log"));
        let second = f.collect(None).unwrap();
        assert!(!fs::read_to_string(&second).unwrap().contains("steam-"));

        assert_eq!(f.saved().len(), 2);
        assert!(f.saved()[0].starts_with("meu-jogo-edicao-logs-"));
        // Neither the personal folder nor the game received anything.
        assert_eq!(fs::read_dir(f.0.join("home")).unwrap().count(), 2);
        assert_eq!(fs::read_dir(f.0.join("game")).unwrap().count(), 1);
    }

    #[test]
    fn failures_leave_no_partial_archive() {
        let f = Fixture::new(SCRIPT);
        fs::write(f.0.join("game/fail"), "").unwrap();
        assert!(f.collect(Some("../10")).unwrap_err().contains("broken"));
        assert!(f.saved().is_empty());

        let silent = Fixture::new("# logs) $HOME/dlssnr-amd-logs-\nexit 0\n");
        assert!(silent.collect(None).is_err());
        let old = Fixture::new("case x in remove) ;; esac");
        assert!(old.collect(None).unwrap_err().contains("0.0.8.3"));
        assert!(!folder(&old.0.join("backend")).exists());
    }
}
