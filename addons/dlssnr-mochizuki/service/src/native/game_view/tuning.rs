//! NR Control settings of an installed game, changed without a reinstall.
use super::{annotated_row, choice, error, flag, switch, Control, Game, RpcError, Text};
use peligames_addon_kit::native_ui::Section;
use peligames_dlssnr_mochizuki::{
    game::Action,
    tuning::{Kind, Setting},
};

const PREFIX: &str = "game.tuning.";
/// Values of the frame reuse mode, as upstream numbers them.
const UNIDIRECTIONAL: [&str; 2] = ["1", "2"];
const UNSPLIT: [&str; 2] = ["2", "3"];
const GROUPS: [(&str, &[&str]); 3] = [
    ("tuning_latency", &["anti-latency"]),
    (
        "tuning_frame_reuse",
        &[
            "frame-reuse",
            "frame-reuse-mode",
            "frame-reuse-frames",
            "frame-reuse-pacing",
        ],
    ),
    (
        "tuning_picture_memory",
        &[
            "hud-fix",
            "osd",
            "residency",
            "memory-guard",
            "history-precision",
        ],
    ),
];

fn value<'a>(settings: &'a [Setting], id: &str) -> Option<&'a str> {
    settings
        .iter()
        .find(|setting| setting.id == id)
        .map(|setting| setting.value.as_str())
}

/// Frame reuse options appear only where the backend uses them.
fn relevant(settings: &[Setting], id: &str) -> bool {
    let mode = value(settings, "frame-reuse-mode").unwrap_or_default();
    match id {
        "frame-reuse-mode" => value(settings, "frame-reuse") == Some("1"),
        "frame-reuse-frames" => {
            relevant(settings, "frame-reuse-mode") && UNIDIRECTIONAL.contains(&mode)
        }
        "frame-reuse-pacing" => relevant(settings, "frame-reuse-mode") && UNSPLIT.contains(&mode),
        _ => true,
    }
}

fn control(t: &Text, setting: &Setting, enabled: bool) -> Control {
    let id = format!("{PREFIX}{}", setting.id);
    let key = format!("tuning_{}", setting.id);
    let (label, hint) = (t.get(&key), t.get(&format!("{key}_hint")));
    let choices = match setting.kind {
        Kind::Switch => return switch(&id, label, hint, setting.value == "1", enabled),
        Kind::Choice(values) => values
            .iter()
            .map(|value| choice(value, t.get(&format!("{key}_{value}"))))
            .collect(),
        Kind::Number(min, max) => (min..=max)
            .map(|value| choice(&value.to_string(), value.to_string()))
            .collect(),
    };
    annotated_row(
        label,
        hint,
        Control::Select {
            id,
            label: String::new(),
            value: setting.value.clone(),
            choices,
            enabled,
        },
    )
}

pub(super) fn sections(t: &Text, game: &Game, enabled: bool) -> Vec<Section> {
    let settings = &game.inspection.tuning;
    GROUPS
        .iter()
        .filter_map(|(title, ids)| {
            let controls: Vec<_> = ids
                .iter()
                .filter(|id| relevant(settings, id))
                .filter_map(|id| settings.iter().find(|setting| setting.id == *id))
                .map(|setting| control(t, setting, enabled))
                .collect();
            (!controls.is_empty()).then(|| Section {
                title: t.get(title),
                controls,
                ..Default::default()
            })
        })
        .collect()
}

pub(super) fn owns(id: &str) -> bool {
    id.starts_with(PREFIX)
}

pub(super) fn action(game: &Game, id: &str, value: &str) -> Result<Action, RpcError> {
    let setting = id
        .strip_prefix(PREFIX)
        .and_then(|id| game.inspection.tuning.iter().find(|item| item.id == id))
        .ok_or_else(|| error("Invalid DLSSNR game action"))?;
    let value = match setting.kind {
        Kind::Switch => u8::from(flag(value)?).to_string(),
        _ => value.to_owned(),
    };
    Ok(Action::Tuning {
        setting: setting.id.into(),
        value,
    })
}
