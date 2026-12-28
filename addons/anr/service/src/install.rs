//! Puts ANR in a game and takes it out, leaving the game's own files as they were.
use crate::{
    component::Package,
    failure::{Failure, Result},
    game::{
        self, ANR, DISABLE_HUDLESS, FG_INPUT, FG_ON, FG_PROVIDER, Game, Installation, RECEIPT,
        Setting,
    },
    recorder,
};
use peligames_mod_config::{DirectoryLock, ini as optiscaler, write_atomic};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use std::{fs, io, path::Path};

/// DLLs that a game may load OptiScaler through; the first one is the usual.
pub const LOADERS: [&str; 3] = ["dxgi.dll", "winmm.dll", "version.dll"];

/// What OptiScaler needs to hand the frames of the game to ANR.
const ROUTE: [(Setting, &str); 3] = [
    (FG_INPUT, FG_ON),
    (FG_PROVIDER, ANR),
    (DISABLE_HUDLESS, "false"),
];

/// Whether the full package would take the place of an OptiScaler that is already there.
pub fn replaces(directory: &Path) -> bool {
    game::optiscaler_ini(directory).is_file() || directory.join("OptiScaler").is_dir()
}

/// Installs, or updates the files of what is installed. Settings already made are kept.
/// Answers with the launch line that the game needs, when it needs one.
pub fn install(root: &Path, directory: &Path, target: &Installation) -> Result<Option<String>> {
    if !Package::Anr.ready(root) {
        return Err(Failure::MissingAnr);
    }
    let package = Package::Anr.folder(root);
    match target {
        Installation::Full { loader } => {
            full(&package.join("full/game"), directory, loader).map(Some)
        }
        Installation::Addon => addon(&package.join("addon").join(ANR), directory).map(|()| None),
    }
}

fn full(package: &Path, directory: &Path, loader: &str) -> Result<String> {
    if !LOADERS.contains(&loader) {
        return Err(Failure::Value);
    }
    let _lock = DirectoryLock::acquire(directory)?;
    let own = directory.join("OptiScaler");
    let receipt = game::full_receipt(directory);
    let ini = game::optiscaler_ini(directory);
    let first = !receipt.is_file();
    if first {
        let backup = own.join("nr_fg_backup");
        fs::create_dir_all(&backup)?;
        let mut originals = Map::new();
        for name in [loader, "OptiScaler.ini"] {
            let existing = directory.join(name);
            if existing.is_file() {
                fs::copy(&existing, backup.join(name))?;
                originals.insert(name.into(), hash(&existing)?.into());
            }
        }
        write_receipt(&receipt, &json!({"originals": originals, "proxy": loader}))?;
    }
    fs::copy(package.join("dxgi.dll"), directory.join(loader))?;
    if !ini.is_file() {
        fs::copy(package.join("OptiScaler.ini"), &ini)?;
    } else if first {
        route(&ini)?;
    }
    keeping(
        &own.join("custom").join(ANR).join("dlssg/nr_fg.ini"),
        || copy(&package.join("OptiScaler"), &own),
    )?;
    let library = loader.trim_end_matches(".dll");
    Ok(format!("WINEDLLOVERRIDES=\"{library}=n,b\" %command%"))
}

fn addon(package: &Path, directory: &Path) -> Result<()> {
    let ini = game::optiscaler_ini(directory);
    if !ini.is_file() {
        return Err(Failure::MissingOptiScaler);
    }
    let _lock = DirectoryLock::acquire(directory)?;
    let [inside, beside] = game::anr_folders(directory);
    let target = if directory.join("OptiScaler").is_dir() {
        inside
    } else {
        beside
    };
    let receipt = target.join(RECEIPT);
    let first = !receipt.is_file();
    if first {
        let game = Game::read(directory);
        let before: Map<_, _> = ROUTE
            .iter()
            .map(|(setting, routed)| {
                // ANR may be there already, put by hand: it is not what to go back to.
                let own = game.value(*setting);
                let own = own.filter(|own| *setting != FG_PROVIDER || own != routed);
                (setting.key().into(), own.unwrap_or_default().into())
            })
            .collect();
        fs::create_dir_all(&target)?;
        write_receipt(&receipt, &json!({"optiscaler_ini": ini, "before": before}))?;
    }
    keeping(&target.join("dlssg/nr_fg.ini"), || copy(package, &target))?;
    if first { route(&ini) } else { Ok(()) }
}

pub fn remove(directory: &Path) -> Result<()> {
    let _lock = DirectoryLock::acquire(directory)?;
    if game::full_receipt(directory).is_file() {
        return remove_full(directory);
    }
    for folder in game::anr_folders(directory) {
        if folder.is_dir() {
            restore_route(directory, &folder.join(RECEIPT))?;
            fs::remove_dir_all(&folder)?;
        }
    }
    recorder::forget_anr(directory)
}

fn remove_full(directory: &Path) -> Result<()> {
    let own = directory.join("OptiScaler");
    let receipt: Value =
        serde_json::from_slice(&fs::read(game::full_receipt(directory))?).unwrap_or_default();
    let loader = receipt["proxy"].as_str().unwrap_or(LOADERS[0]);
    for name in [loader, "OptiScaler.ini"] {
        let target = directory.join(name);
        match receipt["originals"][name].as_str() {
            Some(expected) => {
                let original = own.join("nr_fg_backup").join(name);
                if original.is_file() && hash(&original)? == expected {
                    fs::copy(&original, &target)?;
                }
            }
            None => delete(&target)?,
        }
    }
    delete(&directory.join("OptiScaler.log"))?;
    Ok(fs::remove_dir_all(&own)?)
}

/// Puts the options of OptiScaler back; the ones that were not written are taken out again.
fn restore_route(directory: &Path, receipt: &Path) -> Result<()> {
    let ini = game::optiscaler_ini(directory);
    let Ok(receipt) = fs::read(receipt) else {
        return Ok(());
    };
    let receipt: Value = serde_json::from_slice(&receipt).unwrap_or_default();
    let Some(before) = receipt["before"].as_object().filter(|_| ini.is_file()) else {
        return Ok(());
    };
    game::edit(&ini, |text| {
        before.iter().fold(text.to_owned(), |text, (key, value)| {
            let value = value.as_str().filter(|value| !value.is_empty());
            optiscaler::put(&text, "FrameGen", key, value)
        })
    })
}

fn route(ini: &Path) -> Result<()> {
    game::edit(ini, |text| {
        ROUTE
            .iter()
            .fold(text.to_owned(), |text, (setting, value)| {
                setting.put(&text, value)
            })
    })
}

/// Runs `replace` and puts back the settings file that the person may have changed.
pub(crate) fn keeping(profile: &Path, replace: impl FnOnce() -> Result<()>) -> Result<bool> {
    let own = fs::read_to_string(profile).ok();
    replace()?;
    if let Some(text) = &own {
        write_atomic(profile, text)?;
    }
    Ok(own.is_some())
}

pub(crate) fn copy(source: &Path, target: &Path) -> Result<()> {
    for entry in walkdir::WalkDir::new(source) {
        let entry = entry.map_err(io::Error::from)?;
        let relative = entry
            .path()
            .strip_prefix(source)
            .map_err(io::Error::other)?;
        let own = target.join(relative);
        if entry.file_type().is_dir() {
            fs::create_dir_all(&own)?;
        } else if entry.file_type().is_file() {
            fs::copy(entry.path(), &own)?;
        }
    }
    Ok(())
}

fn delete(path: &Path) -> Result<()> {
    match fs::remove_file(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error.into()),
        _ => Ok(()),
    }
}

fn write_receipt(path: &Path, receipt: &Value) -> Result<()> {
    Ok(write_atomic(path, &format!("{receipt:#}\n"))?)
}

fn hash(path: &Path) -> Result<String> {
    Ok(format!("{:x}", Sha256::digest(fs::read(path)?)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        fixture::{Fixture, OPTISCALER},
        game::RECORDER,
    };

    const PROFILE: &str = "OptiScaler/custom/Apex Neural Rendering FG/dlssg/nr_fg.ini";

    fn full(loader: &str) -> Installation {
        Installation::Full {
            loader: loader.into(),
        }
    }

    #[test]
    fn the_full_package_gives_the_original_files_back() {
        let files = Fixture::new();
        files.anr();
        files.write("version.dll", "of the game");
        files.write("OptiScaler.ini", "[Menu]\r\nScale=2.0\r\n");
        assert!(replaces(&files.game));
        install(&files.root, &files.game, &full("version.dll")).unwrap();
        assert_eq!(files.read("version.dll"), "optiscaler");
        let game = Game::read(&files.game);
        assert_eq!(game.installation, Some(full("version.dll")));
        assert!(game.generating() && game.provider() == ANR);

        remove(&files.game).unwrap();
        assert_eq!(files.read("version.dll"), "of the game");
        assert_eq!(files.read("OptiScaler.ini"), "[Menu]\r\nScale=2.0\r\n");
        assert!(!files.has("OptiScaler"));
    }

    #[test]
    fn updating_keeps_the_choices_of_the_person() {
        for beside in [false, true] {
            let files = Fixture::new();
            files.anr();
            let target = if beside {
                files.write("OptiScaler.ini", OPTISCALER);
                fs::create_dir_all(files.game.join("OptiScaler")).unwrap();
                Installation::Addon
            } else {
                full("dxgi.dll")
            };
            install(&files.root, &files.game, &target).unwrap();
            game::save(&files.game, FG_INPUT, game::FG_OFF).unwrap();
            game::save(&files.game, FG_PROVIDER, RECORDER).unwrap();
            files.write(PROFILE, "max_generated = 2\n");
            install(&files.root, &files.game, &target).unwrap();
            let game = Game::read(&files.game);
            assert!(!game.generating() && game.provider() == RECORDER);
            assert_eq!(files.read(PROFILE), "max_generated = 2\n");
        }
    }

    #[test]
    fn an_installation_made_by_an_earlier_version_is_recognized_and_removed() {
        let files = Fixture::new();
        files.write("OptiScaler.ini", OPTISCALER);
        let folder = "custom/Apex Neural Rendering FG";
        files.write(&format!("{folder}/dlssg/nvngx_dlssg.dll"), "anr");
        files.write(
            &format!("{folder}/nr_fg_install.json"),
            r#"{"optiscaler_ini":"x","before":{"FGInput":"upscaler","FGNvngxReplacement":"","DisableHudless":"true"}}"#,
        );
        assert_eq!(
            Game::read(&files.game).installation,
            Some(Installation::Addon)
        );
        remove(&files.game).unwrap();
        let game = Game::read(&files.game);
        assert_eq!(game.installation, None);
        assert_eq!(game.value(FG_INPUT), Some("upscaler"));
        assert_eq!(game.value(FG_PROVIDER), None);
        assert_eq!(game.value(DISABLE_HUDLESS), Some("true"));

        let files = Fixture::new();
        files.write("dxgi.dll", "optiscaler");
        files.write("OptiScaler.ini", OPTISCALER);
        files.write(
            "OptiScaler/nr_fg_install.json",
            r#"{"originals":{},"proxy":"dxgi.dll"}"#,
        );
        remove(&files.game).unwrap();
        assert!(!files.has("dxgi.dll") && !files.has("OptiScaler.ini"));
        assert!(!files.has("OptiScaler"));
    }
}
