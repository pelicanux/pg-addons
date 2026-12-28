//! Simple choices of the capture tab and the technical fields behind them.
use peligames_gpu_screen_recorder::capture::selection::Selection;

pub(super) const CUSTOM: &str = "custom";
const GAME_SOUND: &str = "game:auto";
const COMPUTER_SOUND: &str = "default_output";

struct Quality {
    id: &'static str,
    resolution: &'static str,
    fps: u16,
    detail: &'static str,
}

const QUALITIES: [Quality; 3] = [
    Quality {
        id: "light",
        resolution: "854x480",
        fps: 30,
        detail: "medium",
    },
    Quality {
        id: "balanced",
        resolution: "1280x720",
        fps: 60,
        detail: "high",
    },
    Quality {
        id: "high",
        resolution: "1920x1080",
        fps: 60,
        detail: "very_high",
    },
];

pub(super) fn qualities() -> impl Iterator<Item = &'static str> {
    QUALITIES.iter().map(|quality| quality.id)
}

pub(super) fn quality(selection: &Selection) -> &'static str {
    QUALITIES
        .iter()
        .find(|quality| {
            selection.rate_control == "qp"
                && selection.resolution == quality.resolution
                && selection.fps == quality.fps
                && selection.quality_preset == quality.detail
        })
        .map_or(CUSTOM, |quality| quality.id)
}

pub(super) fn set_quality(selection: &mut Selection, id: &str) {
    if let Some(quality) = QUALITIES.iter().find(|quality| quality.id == id) {
        selection.resolution = quality.resolution.into();
        selection.fps = quality.fps;
        selection.quality_preset = quality.detail.into();
        selection.rate_control = "qp".into();
        selection.codec = "auto".into();
    }
}

/// A device or application was chosen in the detailed settings.
pub(super) fn custom_sound(selection: &Selection) -> bool {
    ![GAME_SOUND, COMPUTER_SOUND].contains(&selection.output_source.as_str())
}

pub(super) fn sound(selection: &Selection) -> &'static str {
    if !selection.desktop_audio {
        "none"
    } else if custom_sound(selection) {
        CUSTOM
    } else if selection.output_source == GAME_SOUND {
        "game"
    } else {
        "computer"
    }
}

pub(super) fn set_sound(selection: &mut Selection, id: &str) {
    selection.desktop_audio = id != "none";
    match id {
        "game" => selection.output_source = GAME_SOUND.into(),
        "computer" => selection.output_source = COMPUTER_SOUND.into(),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_quality_is_recognized_after_being_chosen() {
        let mut selection = Selection::default();
        assert_eq!(quality(&selection), "balanced");
        for id in qualities() {
            selection.codec = "h264".into();
            selection.rate_control = "cbr".into();
            set_quality(&mut selection, id);
            assert_eq!(quality(&selection), id);
            assert_eq!(selection.codec, "auto");
            selection.validate().unwrap();
        }
        for change in [
            |s: &mut Selection| s.fps = 144,
            |s: &mut Selection| s.resolution = "0x0".into(),
            |s: &mut Selection| s.quality_preset = "ultra".into(),
            |s: &mut Selection| s.rate_control = "cbr".into(),
        ] {
            let mut custom = selection.clone();
            change(&mut custom);
            assert_eq!(quality(&custom), CUSTOM);
            let before = custom.clone();
            set_quality(&mut custom, CUSTOM);
            assert_eq!(custom, before);
        }
    }

    #[test]
    fn turning_the_sound_off_keeps_the_chosen_source() {
        let mut selection = Selection::default();
        assert_eq!(sound(&selection), "game");
        set_sound(&mut selection, "computer");
        assert_eq!(sound(&selection), "computer");
        selection.output_source = "app:Browser".into();
        assert_eq!(sound(&selection), CUSTOM);
        set_sound(&mut selection, "none");
        assert_eq!(sound(&selection), "none");
        assert!(custom_sound(&selection));
        set_sound(&mut selection, CUSTOM);
        assert_eq!(selection.output_source, "app:Browser");
        assert!(selection.desktop_audio);
        set_sound(&mut selection, "game");
        assert_eq!(sound(&selection), "game");
    }
}
