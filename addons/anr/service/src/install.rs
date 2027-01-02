//! Puts ANR in a game and takes it out, leaving the game's own files as they were.
use crate::{
    component::{Package, anr_files},
    failure::{Failure, Result},
    game::{
        self, AGILITY, ANR, DEFAULTS, DISABLE_HUDLESS, FG_INPUT, FG_ON, FG_PROVIDER, FORWARD,
        FORWARD_ANR, Game, Installation, LARGEST, OLDER_ANR, RECEIPT, SMALLEST, Setting, UPSCALER,
    },
    ini, recorder,
};
use peligames_mod_config::{DirectoryLock, ini as optiscaler, write_atomic};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use std::{fs, io, path::Path};

/// DLLs that a game may load OptiScaler through; the first one is the usual.
pub const LOADERS: [&str; 3] = ["dxgi.dll", "winmm.dll", "version.dll"];

/// What OptiScaler needs to hand the frames of the game to ANR.
const ROUTE: [(Setting, &str); 6] = [
    (FG_INPUT, FG_ON),
    (FG_PROVIDER, ANR),
    (DISABLE_HUDLESS, "false"),
    (AGILITY, "false"),
    (SMALLEST, "true"),
    (LARGEST, "auto"),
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
        Installation::Addon => addon(&anr_files(&package), directory).map(|()| None),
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
        route(&ini, &ROUTE)?;
    }
    let custom = own.join("custom");
    replace(&custom.join(ANR), || {
        copy(&package.join("OptiScaler"), &own)
    })?;
    if leave_older(directory, &custom)? {
        route(&ini, &ROUTE[3..])?;
    }
    let library = loader.trim_end_matches(".dll");
    Ok(format!("WINEDLLOVERRIDES=\"{library}=n,b\" %command%"))
}

fn addon(package: &Path, directory: &Path) -> Result<()> {
    let ini = game::optiscaler_ini(directory);
    if !ini.is_file() {
        return Err(Failure::MissingOptiScaler);
    }
    let _lock = DirectoryLock::acquire(directory)?;
    let inside = directory.join("OptiScaler");
    let custom = if inside.is_dir() {
        inside
    } else {
        directory.into()
    }
    .join("custom");
    let target = custom.join(ANR);
    let receipt = target.join(RECEIPT);
    let game = Game::read(directory);
    let mut before = [receipt.clone(), custom.join(OLDER_ANR).join(RECEIPT)]
        .iter()
        .find_map(|receipt| read_before(receipt))
        .unwrap_or_default();
    // An earlier version changed less: what it did not write is still as it was.
    let fresh = |setting: &Setting| !before.contains_key(setting.key());
    let changes: Vec<_> = ROUTE.into_iter().filter(|(own, _)| fresh(own)).collect();
    let kept: Vec<_> = changes.iter().map(|(setting, _)| *setting).collect();
    let kept = kept.into_iter().chain(Some(UPSCALER).filter(fresh));
    for setting in kept.collect::<Vec<_>>() {
        // ANR may be there already, put by hand: it is not what to go back to.
        let own = game.value(setting).filter(|own| *own != ANR);
        before.insert(setting.key().into(), own.unwrap_or_default().into());
    }
    fs::create_dir_all(&target)?;
    write_receipt(&receipt, &json!({"optiscaler_ini": ini, "before": before}))?;
    replace(&target, || copy(package, &target))?;
    leave_older(directory, &custom)?;
    route(&ini, &changes)
}

/// Puts the new files of ANR in its `folder`, without the ones that it no longer has.
fn replace(folder: &Path, copy: impl FnOnce() -> Result<()>) -> Result<()> {
    keeping(&folder.join("dlssg/nr_fg.ini"), || {
        keeping(&folder.join("dlss/anr_sr.ini"), || {
            for part in ["dlss", "dlssg"] {
                discard(&folder.join(part))?;
            }
            copy()
        })
        .map(drop)
    })
    .map(drop)
}

/// Takes the ANR that had another name out of `custom`, and its choices to the new one.
/// Answers whether there was one.
fn leave_older(directory: &Path, custom: &Path) -> Result<bool> {
    let older = custom.join(OLDER_ANR);
    if !older.is_dir() {
        return Ok(false);
    }
    if let Ok(text) = fs::read_to_string(older.join("dlssg/nr_fg.ini")) {
        let chosen = ini::parse(&text);
        game::edit(&custom.join(ANR).join("dlssg/nr_fg.ini"), |text| {
            DEFAULTS.iter().fold(text.to_owned(), |text, (key, _)| {
                chosen
                    .get(*key)
                    .map_or(text.clone(), |value| ini::put(&text, key, value))
            })
        })?;
    }
    let game = Game::read(directory);
    if game.value(FG_PROVIDER) == Some(ANR) {
        route(&game::optiscaler_ini(directory), &[(FG_PROVIDER, ANR)])?;
    }
    if game.value(FORWARD) == Some(FORWARD_ANR) {
        let profile = game::recorder_profile(directory);
        game::edit(&profile, |text| FORWARD.put(text, FORWARD_ANR))?;
    }
    discard(&older)?;
    Ok(true)
}

fn discard(folder: &Path) -> Result<()> {
    match fs::remove_dir_all(folder) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error.into()),
        _ => Ok(()),
    }
}

/// What the options of OptiScaler were, as the receipt says.
fn read_before(receipt: &Path) -> Option<Map<String, Value>> {
    let receipt: Value = serde_json::from_slice(&fs::read(receipt).ok()?).ok()?;
    receipt["before"].as_object().cloned()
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
    let Some(before) = read_before(receipt).filter(|_| ini.is_file()) else {
        return Ok(());
    };
    // The person may have chosen ANR for this one too, or something else, which stays.
    let upscaler = Game::read(directory).value(UPSCALER) == Some(ANR);
    let upscaler = Some(UPSCALER).filter(|_| upscaler);
    let settings = ROUTE.into_iter().map(|(setting, _)| setting);
    game::edit(&ini, |text| {
        settings.chain(upscaler).fold(text.to_owned(), |text, own| {
            let Setting::OptiScaler(section, key) = own else {
                return text;
            };
            let value = match before.get(key).and_then(Value::as_str) {
                // An earlier version did not touch it.
                None if own != UPSCALER => return text,
                value => value.filter(|value| !value.is_empty()),
            };
            optiscaler::put(&text, section, key, value)
        })
    })
}

fn route(ini: &Path, changes: &[(Setting, &str)]) -> Result<()> {
    game::edit(ini, |text| {
        changes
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

    const PROFILE: &str = "OptiScaler/custom/Apex Neural Rendering/dlssg/nr_fg.ini";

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

    #[test]
    fn updating_from_the_one_with_another_name_keeps_the_choices_and_the_way_back() {
        for beside in [false, true] {
            let files = Fixture::new();
            files.anr();
            let ini = OPTISCALER.replace("=Apex Neural Rendering", "=Apex Neural Rendering FG");
            files.write("OptiScaler.ini", &ini);
            let older = "OptiScaler/custom/Apex Neural Rendering FG";
            files.write(&format!("{older}/dlssg/nvngx_dlssg.dll"), "older");
            files.write(&format!("{older}/dlssg/nr_fg.ini"), "max_generated = 2\n");
            let target = if beside {
                files.write(
                    &format!("{older}/nr_fg_install.json"),
                    r#"{"before":{"FGInput":"upscaler","FGNvngxReplacement":"","DisableHudless":"true"}}"#,
                );
                Installation::Addon
            } else {
                files.write("dxgi.dll", "older");
                files.write(
                    "OptiScaler/nr_fg_install.json",
                    r#"{"originals":{},"proxy":"dxgi.dll"}"#,
                );
                full("dxgi.dll")
            };
            let game = Game::read(&files.game);
            assert_eq!(
                (game.provider(), &game.installation),
                (ANR, &Some(target.clone()))
            );
            // Until it is updated, what is chosen has to be what is there.
            game::save(&files.game, FG_PROVIDER, RECORDER).unwrap();
            game::save(&files.game, FG_PROVIDER, ANR).unwrap();
            assert!(
                files
                    .read("OptiScaler.ini")
                    .contains("FGNvngxReplacement = Apex Neural Rendering FG")
            );
            assert_eq!(
                game::save(&files.game, UPSCALER, ANR),
                Err(Failure::OlderAnr)
            );

            install(&files.root, &files.game, &target).unwrap();
            let text = files.read("OptiScaler.ini");
            assert!(
                text.contains("FGNvngxReplacement = Apex Neural Rendering\n"),
                "{text}"
            );
            assert!(!files.has(older));
            let game = Game::read(&files.game);
            assert_eq!(game.value(Setting::Anr("max_generated")), Some("2"));
            assert_eq!(game.value(Setting::Anr("path")), Some("auto"));
            assert_eq!(game.value(AGILITY), Some("false"));
            game::save(&files.game, UPSCALER, ANR).unwrap();

            remove(&files.game).unwrap();
            let game = Game::read(&files.game);
            assert_eq!(game.installation, None);
            if beside {
                assert_eq!(game.value(FG_INPUT), Some("upscaler"));
                assert_eq!(game.value(UPSCALER), Some("dlss"));
                assert_eq!((game.value(AGILITY), game.value(FG_PROVIDER)), (None, None));
            }
        }
    }

    #[test]
    fn files_that_the_new_version_does_not_have_do_not_stay() {
        let files = Fixture::new();
        files.anr();
        install(&files.root, &files.game, &full("dxgi.dll")).unwrap();
        let kernel = "OptiScaler/custom/Apex Neural Rendering/dlssg/old.nrx";
        let upscaling = "OptiScaler/custom/Apex Neural Rendering/dlss/anr_sr.ini";
        files.write(kernel, "old");
        files.write(upscaling, "sr = 0\n");
        install(&files.root, &files.game, &full("dxgi.dll")).unwrap();
        assert!(!files.has(kernel));
        assert_eq!(files.read(upscaling), "sr = 0\n");
    }
}
