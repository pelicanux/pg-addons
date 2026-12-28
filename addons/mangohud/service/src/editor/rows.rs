//! Rows and fields shared by the tabs of the editor.
use crate::view::{choice, select, t};
use peligames_addon_kit::native_ui::{Choice, Control, RangePreview, RangeUnit, SwitchStyle};
use peligames_desktop::monitoring::{self as model, Settings, Spec};

pub(super) fn heading(title: &str, hint: &str, badge: &str) -> Control {
    Control::SettingsHeading {
        title: title.into(),
        hint: hint.into(),
        badge: badge.into(),
        accent: false,
    }
}

pub(super) fn row(label: &str, hint: &str, controls: Vec<Control>) -> Control {
    Control::SettingRow {
        label: label.into(),
        hint: hint.into(),
        reorder: None,
        marker: None,
        icon: String::new(),
        controls,
    }
}

pub(super) fn segments(
    id: &str,
    value: impl Into<String>,
    choices: impl IntoIterator<Item = Choice>,
) -> Control {
    Control::Segmented {
        id: id.into(),
        value: value.into(),
        choices: choices.into_iter().collect(),
    }
}

pub(super) fn switch(key: &str, settings: &Settings) -> Control {
    Control::Switch {
        appearance: SwitchStyle::Rail,
        id: format!("config.{key}"),
        label: String::new(),
        hint: String::new(),
        checked: model::enabled(settings, key),
        enabled: true,
        on: "true".into(),
        off: "false".into(),
    }
}

pub(super) fn spec_row(spec: &Spec, settings: &Settings, pt: bool) -> Control {
    let id = format!("field.{}", spec.key);
    let label = if pt {
        spec.label.clone()
    } else {
        spec.key.replace('_', " ")
    };
    let value = settings.get(&spec.key).unwrap_or(&spec.default);
    let control = match spec.kind.as_str() {
        "toggle" => switch(&spec.key, settings),
        "shortcut" => Control::KeyBinding {
            id,
            label: String::new(),
            value: value.as_str().unwrap_or_default().into(),
            default: spec.default.as_str().unwrap_or_default().into(),
            enabled: true,
        },
        "select" => {
            let data = model::editor();
            select(
                id,
                "",
                value.as_str().unwrap_or_default(),
                spec.values
                    .iter()
                    .flatten()
                    .map(|value| {
                        let localized = pt
                            .then(|| {
                                data.SELECT_LABELS
                                    .get(&spec.key)
                                    .and_then(|labels| labels.get(value))
                            })
                            .flatten();
                        choice(
                            value,
                            localized
                                .map(String::as_str)
                                .unwrap_or(if value.is_empty() {
                                    t(pt, "Nenhum", "None")
                                } else {
                                    value
                                }),
                        )
                    })
                    .collect(),
            )
        }
        "color" => Control::ColorField {
            id,
            value: value.as_str().unwrap_or("FFFFFF").into(),
            enabled: true,
        },
        "number" => {
            let min = spec.min.unwrap_or(0.);
            let max = spec.max.unwrap_or(1000.);
            Control::NumberField {
                id,
                value: value.as_f64().unwrap_or(min).clamp(min, max),
                min,
                max,
                step: spec.step.unwrap_or(1.),
            }
        }
        _ => Control::PlainField {
            id,
            value: value.as_str().unwrap_or_default().into(),
            placeholder: String::new(),
        },
    };
    row(&label, "", vec![control])
}

pub(super) fn range_row(
    settings: &Settings,
    key: &str,
    label: &str,
    hint: &str,
    (min, max, step): (f64, f64, f64),
    unit: RangeUnit,
    preview: RangePreview,
) -> Control {
    row(
        label,
        hint,
        vec![Control::Range {
            id: format!("field.{key}"),
            value: model::number(settings, key).clamp(min, max),
            min,
            max,
            step,
            unit,
            preview: Some(preview),
        }],
    )
}

pub(super) fn option_row(settings: &Settings, key: &str, pt: bool) -> Control {
    spec_row(
        model::specs()
            .iter()
            .find(|spec| spec.key == key)
            .expect("known monitoring option"),
        settings,
        pt,
    )
}
