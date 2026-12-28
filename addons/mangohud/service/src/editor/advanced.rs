//! The advanced tab: every MangoHud option, by category, with a search.
use super::{Columns, metrics::gpu_row, rows::spec_row};
use crate::view::t;
use peligames_addon_kit::native_ui::Control;
use peligames_desktop::monitoring::{self as model, GpuInfo, Settings, Spec};

/// Categories of each column. The look comes under the preview that shows it.
const LEFT: [(&str, &str); 3] = [("fps", "FPS and frames"), ("gpu", "GPU"), ("cpu", "CPU")];
const RIGHT: [(&str, &str); 4] = [
    ("visual", "Appearance"),
    ("extras", "System and extras"),
    ("logs", "Performance logging"),
    ("launcher", "Launcher"),
];

pub(super) fn search(value: &str, pt: bool) -> Control {
    Control::Input {
        id: "profile.search".into(),
        label: String::new(),
        placeholder: t(
            pt,
            "Buscar opção (ex.: vsync, bateria, ventoinha)",
            "Find an option (e.g. vsync, battery, fan)",
        )
        .into(),
        value: value.into(),
        submit_label: String::new(),
        enabled: true,
    }
}

pub(super) fn columns(search: &str, settings: &Settings, gpus: &[GpuInfo], pt: bool) -> Columns {
    let options = if search.is_empty() {
        model::specs()
    } else {
        model::search_options(search)
    };
    let mut left = categories(&LEFT, &options, settings, gpus, pt);
    let mut right = categories(&RIGHT, &options, settings, gpus, pt);
    // Results stay beside the search field when only the other column has any.
    if left.is_empty() {
        left = std::mem::take(&mut right);
    }
    if left.is_empty() {
        left.push(Control::Text {
            label: String::new(),
            text: t(pt, "Nenhuma opção encontrada.", "No matching options.").into(),
        });
    }
    Columns { left, right }
}

fn categories(
    categories: &[(&str, &str)],
    options: &[Spec],
    settings: &Settings,
    gpus: &[GpuInfo],
    pt: bool,
) -> Vec<Control> {
    let names = model::editor().SECTION_NAMES;
    let mut rows = Vec::new();
    for &(key, english) in categories {
        let mut group = options
            .iter()
            .filter(|spec| {
                spec.section == key
                    && !["launcher_enabled", "launcher_sync_system", "gpu_list"]
                        .contains(&spec.key.as_str())
            })
            .peekable();
        if group.peek().is_none() {
            continue;
        }
        rows.push(Control::SettingsHeading {
            title: if pt {
                names.get(key).map(String::as_str).unwrap_or(english)
            } else {
                english
            }
            .into(),
            hint: String::new(),
            badge: String::new(),
            accent: true,
        });
        rows.extend(group.map(|spec| {
            if spec.key == "pci_dev" {
                gpu_row(gpus, settings, pt)
            } else {
                spec_row(spec, settings, pt)
            }
        }));
    }
    rows
}
