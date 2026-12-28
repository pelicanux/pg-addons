//! File summaries for the mod details.
use super::{plain_text::plain_text, queue_graph::nexus_file_category};
use crate::{commands::api::{self, GameView}, native::UiText};
use peligames_addon_kit::native_ui::{Choice, Control, DisclosureCard, Section, StatusTone};
use serde_json::Value;
use std::cmp::Reverse;

pub(super) fn detail_section(
    t: &UiText,
    game: &GameView,
    mod_id: u64,
    details: &Value,
    files: &[Value],
    manager_available: bool,
) -> Section {
    let mut controls = Vec::new();
    if !manager_available {
        controls.push(Control::Text {
            label: String::new(),
            text: if details["supports_vortex"].as_bool() == Some(false) {
                t.pick(
                    "Este mod não oferece download pelo gerenciador. Consulte a página do Nexus para baixar manualmente.",
                    "This mod doesn't offer manager downloads. Check its Nexus page for a manual download.",
                )
            } else {
                t.pick("Nenhum arquivo compatível com o gerenciador foi listado.", "No manager-compatible files were listed.")
            }.into(),
        });
    }
    for (heading, group) in groups(
        t,
        files.iter().filter(|file| nexus_file_category(file) != 4),
    ) {
        let body = group
            .into_iter()
            .map(|file| {
                let fields = FileFields::new(file, heading, t);
                let size = size_label(file);
                let mut text = format!(
                    "{} · {size} · {}\n{}",
                    fields.version, fields.category, fields.filename
                );
                if !fields.description.is_empty() {
                    text.push('\n');
                    text.extend(fields.description.chars().take(240));
                }
                Control::Row {
                    label: fields.title.into(),
                    text,
                    controls: Vec::new(),
                }
            })
            .collect();
        controls.push(Control::StatusCard {
            icon: "download".into(),
            tone: StatusTone::Muted,
            title: heading.into(),
            subtitle: String::new(),
            body,
            actions: Vec::new(),
        });
    }
    let old_heading = t.pick("Versões antigas", "Old versions");
    let old_files: Vec<_> = files
        .iter()
        .filter(|file| nexus_file_category(file) == 4)
        .filter_map(|file| {
            let id = file["file_id"].as_u64().filter(|id| *id != 0)?;
            let fields = FileFields::new(file, old_heading, t);
            let size = file["size"].as_u64().unwrap_or_default() as f64 / 1024.;
            Some(DisclosureCard {
                title: fields.title.into(),
                metadata: format!("{} · {size:.1} MB · {}", fields.version, fields.category),
                detail: fields.filename.into(),
                description: fields.description.chars().take(1800).collect(),
                action_id: format!("catalog.detail.file.{id}"),
                action_icon: "download".into(),
                action_label: format!(
                    "{}: {} · {}",
                    t.pick("Baixar no Nexus", "Download on Nexus"),
                    fields.title,
                    fields.version
                ),
                action_enabled: !game.running && api::supported_archive_file(fields.filename),
            })
        })
        .collect();

    if !old_files.is_empty() {
        controls.push(Control::DisclosureGrid {
            id: format!("catalog.detail.old_files.{mod_id}"),
            label: format!("{old_heading} ({})", old_files.len()),
            cards: old_files,
        });
    }
    Section {
        title: t.pick("Arquivos disponíveis", "Available files").into(),
        columns: false,
        controls,
    }
}

pub(super) fn groups<'a>(
    t: &UiText,
    files: impl IntoIterator<Item = &'a Value>,
) -> Vec<(&'static str, Vec<&'a Value>)> {
    let mut files: Vec<_> = files.into_iter().collect();
    files.sort_by_key(|file| Reverse(file["uploaded_timestamp"].as_u64()));
    [
        (1, t.pick("Arquivos principais", "Main files")),
        (3, t.pick("Arquivos opcionais", "Optional files")),
        (2, t.pick("Atualizações e patches", "Updates and patches")),
        (5, t.pick("Outros arquivos", "Other files")),
        (4, t.pick("Versões antigas", "Old versions")),
    ]
    .into_iter()
    .filter_map(|(category, heading)| {
        let group: Vec<_> = files
            .iter()
            .copied()
            .filter(|file| {
                let kind = nexus_file_category(file);
                kind == category || (category == 5 && ![1, 2, 3, 4].contains(&kind))
            })
            .collect();
        (!group.is_empty()).then_some((heading, group))
    })
    .collect()
}

pub(super) fn metadata(t: &UiText, file: &Value) -> Vec<Choice> {
    let mut fields = Vec::new();
    let mut add = |label: &str, value: String| {
        fields.push(Choice {
            label: label.into(),
            value,
        })
    };
    if let Some(date) = file["uploaded_time"]
        .as_str()
        .filter(|date| !date.is_empty())
    {
        let date = date.split_once('.').map_or(date, |(date, _)| date);
        add(
            t.pick("Publicação", "Uploaded"),
            date.trim_end_matches('Z').replace('T', " "),
        );
    }
    if file["size"].as_u64().is_some_and(|size| size > 0) {
        add(t.pick("Tamanho", "Size"), size_label(file));
    }
    for (key, label) in [
        (
            "unique_downloads",
            t.pick("Downloads únicos", "Unique downloads"),
        ),
        (
            "total_downloads",
            t.pick("Total de downloads", "Total downloads"),
        ),
    ] {
        if let Some(count) = file[key].as_u64() {
            add(label, count.to_string());
        }
    }
    if let Some(version) = file["version"]
        .as_str()
        .filter(|version| !version.is_empty())
    {
        add(t.pick("Versão", "Version"), version.into());
    }
    fields
}

pub(super) fn manual_link(t: &UiText, domain: &str, mod_id: u64) -> Control {
    Control::Link {
        label: t.pick("Baixar manualmente", "Download manually").into(),
        url: format!("https://www.nexusmods.com/{domain}/mods/{mod_id}?tab=files"),
    }
}

fn size_label(file: &Value) -> String {
    let kb = file["size"].as_u64().unwrap_or_default();
    if kb >= 1024 {
        format!("{:.1} MB", kb as f64 / 1024.)
    } else {
        format!("{kb} KB")
    }
}

struct FileFields<'a> {
    title: &'a str,
    version: &'a str,
    category: &'a str,
    filename: &'a str,
    description: String,
}

impl<'a> FileFields<'a> {
    fn new(file: &'a Value, fallback_category: &'a str, t: &UiText) -> Self {
        Self {
            title: file["name"].as_str().unwrap_or(t.pick("Arquivo", "File")),
            version: file["version"].as_str().unwrap_or_default(),
            category: file["category_name"].as_str().unwrap_or(fallback_category),
            filename: file["file_name"].as_str().unwrap_or_default(),
            description: plain_text(file["description"].as_str().unwrap_or_default()),
        }
    }
}
