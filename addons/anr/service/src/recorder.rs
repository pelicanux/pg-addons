//! The nr-record capture in one game. It takes the place of the frame generator in OptiScaler
//! and passes the frames on to the generator chosen in `forward`.
use crate::{
    component::capture_files,
    failure::{Failure, Result},
    game::{self, ANR, FG_PROVIDER, Game, NUKEMS, RECORDER, Setting, UPSCALER},
    install::{copy, keeping},
};
use peligames_mod_config::{DirectoryLock, ini as optiscaler};
use std::{
    fs,
    path::{Path, PathBuf},
};

pub const FORWARD: Setting = Setting::Recorder("forward");
/// ANR, as nr-record finds it from its own folder.
pub const FORWARD_ANR: &str = "..\\..\\Apex Neural Rendering FG\\dlssg\\nvngx_dlssg.dll";
pub const FORWARD_NVIDIA: &str = "nvidia";

fn backup(directory: &Path) -> PathBuf {
    directory.join("OptiScaler/nr_record_backup")
}

/// ANR where nr-record can reach it.
fn beside_anr(directory: &Path) -> bool {
    let [inside, _] = game::anr_folders(directory);
    inside.join("dlssg/nvngx_dlssg.dll").is_file()
}

pub fn install(root: &Path, directory: &Path) -> Result<()> {
    let source = capture_files(root)?;
    let ini = game::optiscaler_ini(directory);
    if !ini.is_file() {
        return Err(Failure::MissingOptiScaler);
    }
    let _lock = DirectoryLock::acquire(directory)?;
    let original = backup(directory).join("OptiScaler.ini");
    if !original.is_file() {
        fs::create_dir_all(backup(directory))?;
        fs::copy(&ini, &original)?;
    }
    let profile = game::recorder_profile(directory);
    let kept = keeping(&profile, || {
        copy(&source, &game::recorder_folder(directory))
    })?;
    if !kept {
        let forward = if beside_anr(directory) {
            FORWARD_ANR
        } else {
            FORWARD_NVIDIA
        };
        game::edit(&profile, |text| FORWARD.put(text, forward))?;
    }
    game::edit(&ini, |text| FG_PROVIDER.put(text, RECORDER))
}

pub fn remove(directory: &Path) -> Result<()> {
    let _lock = DirectoryLock::acquire(directory)?;
    let game = Game::read(directory);
    let ini = game::optiscaler_ini(directory);
    if game.has_optiscaler() {
        let original = fs::read_to_string(backup(directory).join("OptiScaler.ini"))
            .map(|text| optiscaler::sections(&text))
            .unwrap_or_default();
        let before = |section: &str, key: &str| {
            optiscaler::get(&original, section, key)
                .filter(|value| ![RECORDER, ANR].contains(value))
        };
        let generator = if beside_anr(directory) {
            ANR
        } else {
            before("FrameGen", "FGNvngxReplacement").unwrap_or(NUKEMS)
        };
        game::edit(&ini, |text| FG_PROVIDER.put(text, generator))?;
        if game.value(UPSCALER) == Some(RECORDER) {
            let upscaler = before("Upscalers", "Dx12Upscaler").unwrap_or("auto");
            game::edit(&ini, |text| UPSCALER.put(text, upscaler))?;
        }
    }
    for folder in [game::recorder_folder(directory), backup(directory)] {
        if folder.is_dir() {
            fs::remove_dir_all(folder)?;
        }
    }
    Ok(())
}

/// ANR left the game: nr-record stops passing the frames to it.
pub(crate) fn forget_anr(directory: &Path) -> Result<()> {
    if Game::read(directory).value(FORWARD) != Some(FORWARD_ANR) {
        return Ok(());
    }
    game::edit(&game::recorder_profile(directory), |text| {
        FORWARD.put(text, FORWARD_NVIDIA)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{fixture::Fixture, game::Installation};

    #[test]
    fn removing_the_recorder_puts_the_previous_choices_back() {
        let files = Fixture::new();
        files.recorder();
        assert_eq!(
            install(&files.root, &files.game),
            Err(Failure::MissingOptiScaler)
        );
        files.write(
            "OptiScaler.ini",
            "[Upscalers]\nDx12Upscaler=xess\n[FrameGen]\nFGNvngxReplacement=Arturs\n",
        );
        install(&files.root, &files.game).unwrap();
        let game = Game::read(&files.game);
        assert_eq!(game.provider(), RECORDER);
        assert_eq!(game.value(FORWARD), Some(FORWARD_NVIDIA));

        game::save(&files.game, UPSCALER, RECORDER).unwrap();
        remove(&files.game).unwrap();
        let game = Game::read(&files.game);
        assert_eq!(
            (game.provider(), game.value(UPSCALER)),
            ("Arturs", Some("xess"))
        );
        assert!(!game.has_recorder() && !files.has("OptiScaler/nr_record_backup"));
    }

    #[test]
    fn the_recorder_stops_using_anr_when_it_leaves_the_game() {
        let files = Fixture::new();
        files.anr();
        files.recorder();
        files.write("OptiScaler.ini", "[FrameGen]\nFGNvngxReplacement=Nukems\n");
        fs::create_dir_all(files.game.join("OptiScaler")).unwrap();
        crate::install::install(&files.root, &files.game, &Installation::Addon).unwrap();
        install(&files.root, &files.game).unwrap();
        assert_eq!(Game::read(&files.game).value(FORWARD), Some(FORWARD_ANR));
        crate::install::remove(&files.game).unwrap();
        let game = Game::read(&files.game);
        assert_eq!(game.value(FORWARD), Some(FORWARD_NVIDIA));
        assert_eq!(game.provider(), NUKEMS);
    }
}
