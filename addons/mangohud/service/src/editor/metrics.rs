//! The metrics of the HUD: which ones are shown and in what order.
use super::rows::row;
use crate::view::{button, choice, select, t};
use peligames_addon_kit::native_ui::{Control, ReorderItem};
use peligames_desktop::monitoring::{self as model, Settings};

pub(super) fn gpu_row(gpus: &[model::GpuInfo], settings: &Settings, pt: bool) -> Control {
    let mut choices = vec![choice("", t(pt, "Automática", "Automatic"))];
    let mut seen = std::collections::BTreeSet::new();
    for gpu in gpus {
        if seen.insert(gpu.pci_address.clone()) {
            choices.push(choice(&gpu.pci_address, &gpu.model));
        }
    }
    let current = model::text(settings, "pci_dev");
    if !choices.iter().any(|choice| choice.value == current) {
        choices.push(choice(&current, &current));
    }
    row(
        t(pt, "GPU monitorada", "Monitored GPU"),
        "",
        vec![select("config.pci_dev", "", current, choices)],
    )
}

pub(super) fn metrics(settings: &Settings, pt: bool) -> Vec<Control> {
    let blocks = model::blocks();
    let order = model::order(settings);
    let index = |id: &str| order.iter().position(|x| x == id).unwrap_or(usize::MAX);
    let mut groups = model::editor().GROUPS;
    groups.sort_by_key(|group| group.blocks.iter().map(|id| index(id)).min());
    let group_ids: Vec<_> = groups.iter().map(|group| group.id.clone()).collect();
    let mut out = Vec::new();
    for (i, mut group) in groups.into_iter().enumerate() {
        let buttons = [(i.checked_sub(1), "↑"), (i.checked_add(1), "↓")]
            .into_iter()
            .filter_map(|(target, label)| {
                group_ids
                    .get(target?)
                    .map(|to| button(&format!("group.{}.{}", group.id, to), label))
            })
            .collect();
        let title = match group.id.as_str() {
            "cpu" => "CPU",
            "gpu" => "GPU",
            "memory" => "Memory",
            "performance" => "Performance",
            _ => "System",
        };
        let marker = u32::from_str_radix(group.color.trim_start_matches('#'), 16).ok();
        out.push(Control::SettingRow {
            label: if pt { group.title.as_str() } else { title }.to_uppercase(),
            hint: String::new(),
            marker,
            icon: String::new(),
            controls: buttons,
            reorder: Some(ReorderItem {
                action: "profile.move-group".into(),
                group: "groups".into(),
                value: group.id.clone(),
            }),
        });
        group.items.sort_by_key(|item| {
            blocks
                .iter()
                .find(|block| block.keys.contains(&item[0]))
                .map(|block| index(&block.id))
        });
        out.push(Control::Inline {
            controls: group
                .items
                .into_iter()
                .map(|item| {
                    let key = &item[0];
                    // An item with a value of its own is on whenever the option holds any value.
                    let selected = if item.len() > 2 {
                        !model::text(settings, key).is_empty()
                    } else {
                        model::enabled(settings, key)
                    };
                    Control::TogglePill {
                        id: format!("metric.{key}"),
                        label: item[1].clone(),
                        selected,
                        reorder: [
                            "fps",
                            "frame_timing",
                            "fps_metrics",
                            "gpu_stats",
                            "vram",
                            "cpu_stats",
                            "core_load",
                            "ram",
                            "resolution",
                            "time",
                            "wine",
                            "gamemode",
                            "battery",
                        ]
                        .contains(&key.as_str())
                        .then(|| blocks.iter().find(|block| block.keys.contains(key)))
                        .flatten()
                        .map(|block| ReorderItem {
                            action: "profile.move-block".into(),
                            group: group.id.clone(),
                            value: block.id.clone(),
                        }),
                    }
                })
                .collect(),
        });
    }
    out
}
