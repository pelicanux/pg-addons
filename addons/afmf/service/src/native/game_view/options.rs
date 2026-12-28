//! The six options of afmf-linux: two that most people may want, four advanced.
use super::{error, flag, note, row, section, switch, Control, Game, RpcError, Settings, Text};
use crate::native::paragraph;
use peligames_addon_kit::native_ui::{RadioChoice, Section};

pub(super) const PREFIX: &str = "game.tuning.";
const MODE: &str = "game.tuning.performance_mode";
const MIN_FPS: &str = "game.tuning.min_fps";
const SEARCH: &str = "game.tuning.search_mode";
const FAST_MOTION: &str = "game.tuning.fast_motion";
const HUD: &str = "game.tuning.hud_detect";
const PACING: &str = "game.tuning.pacing";
const DEFAULTS: &str = "game.tuning.defaults";
const MAX_FPS: u32 = 240;

pub(super) fn sections(t: Text, game: &Game) -> Vec<Section> {
    let settings = &game.settings;
    let editable = game.editable();
    let pills = |id: &str, label, hint, value: &str, choices: &[(&str, &'static str)]| {
        row(
            t.get(label),
            t.get(hint),
            Control::SegmentedOptions {
                id: id.into(),
                value: value.into(),
                choices: choices
                    .iter()
                    .map(|(value, label)| RadioChoice {
                        value: (*value).into(),
                        label: t.get(label).into(),
                        detail: String::new(),
                        enabled: true,
                    })
                    .collect(),
                enabled: editable,
            },
        )
    };
    let notice = match game.blocker {
        Some(blocker) if !editable => Some(blocker.title(settings.enabled)),
        _ => (!settings.enabled).then_some("options_off"),
    };
    let mut common: Vec<_> = notice.map(|key| note(t.get(key))).into_iter().collect();
    common.extend([
        pills(
            MODE,
            "mode",
            "mode_hint",
            &settings.performance_mode,
            &[
                ("auto", "mode_auto"),
                ("quality", "mode_quality"),
                ("performance", "mode_performance"),
            ],
        ),
        row(
            t.get("min_fps"),
            t.get("min_fps_hint"),
            // The number field has no disabled state. This one is saved when the person leaves it.
            if editable {
                Control::OptionalNumberField {
                    id: MIN_FPS.into(),
                    value: Some(settings.min_fps),
                    min: 0,
                    max: MAX_FPS,
                    step: 1,
                    placeholder: Settings::default().min_fps.to_string(),
                }
            } else {
                paragraph(settings.min_fps.to_string())
            },
        ),
    ]);
    let mut advanced = vec![
        pills(
            SEARCH,
            "search",
            "search_hint",
            &settings.search_mode,
            &[
                ("auto", "search_auto"),
                ("standard", "search_standard"),
                ("high", "search_high"),
            ],
        ),
        pills(
            FAST_MOTION,
            "fast_motion",
            "fast_motion_hint",
            &settings.fast_motion,
            &[
                ("blend", "fast_motion_blend"),
                ("repeat", "fast_motion_repeat"),
            ],
        ),
        row(
            t.get("hud"),
            t.get("hud_hint"),
            switch(HUD, settings.hud_detect, editable),
        ),
        row(
            t.get("pacing"),
            t.get("pacing_hint"),
            switch(PACING, settings.pacing, editable),
        ),
    ];
    if editable && *settings != defaults(settings) {
        advanced.push(Control::LabeledButton {
            id: DEFAULTS.into(),
            label: t.get("defaults").into(),
            icon: "repair".into(),
            enabled: true,
            danger: false,
            quiet: true,
            stretch: false,
            confirmation: Some(t.get("defaults_confirm").into()),
        });
    }
    vec![section("", common), section(t.get("advanced"), advanced)]
}

fn defaults(settings: &Settings) -> Settings {
    Settings {
        enabled: settings.enabled,
        ..Default::default()
    }
}

/// Changes one option and tells how it is confirmed, when that depends on the value.
/// The accepted values are checked by the settings themselves.
pub(super) fn change(
    t: Text,
    settings: &mut Settings,
    id: &str,
    value: &str,
) -> Result<Option<String>, RpcError> {
    match id {
        MODE => settings.performance_mode = value.into(),
        SEARCH => settings.search_mode = value.into(),
        FAST_MOTION => settings.fast_motion = value.into(),
        HUD => settings.hud_detect = flag(t, value)?,
        PACING => settings.pacing = flag(t, value)?,
        DEFAULTS => *settings = defaults(settings),
        MIN_FPS => {
            settings.min_fps = min_fps(t, value.trim())?;
            // The field may still show the number that was typed.
            if value.trim() != settings.min_fps.to_string() && settings.min_fps == MAX_FPS {
                return Ok(Some(t.with("saved_max", "value", &MAX_FPS.to_string())));
            }
        }
        _ => return Err(error("Unknown AFMF option")),
    }
    Ok(None)
}

/// An empty field goes back to the default, which it shows as a hint.
fn min_fps(t: Text, typed: &str) -> Result<u32, RpcError> {
    if typed.is_empty() {
        return Ok(Settings::default().min_fps);
    }
    if !typed.bytes().all(|digit| digit.is_ascii_digit()) {
        return Err(error(t.with(
            "error_min_fps",
            "value",
            &MAX_FPS.to_string(),
        )));
    }
    // Only a number too long to read can fail here.
    Ok(typed.parse().unwrap_or(MAX_FPS).min(MAX_FPS))
}
