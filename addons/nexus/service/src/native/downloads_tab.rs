//! Download queue of a game: progress, what each file still needs and how files get here.
mod actions;
use super::{
    catalog::{browse::effective_domain, detail::requirements_section},
    controls::{self, button, row, section, switch, text},
    format_bytes, safe_id, site_links, UiText,
};
use crate::commands::{
    api::{self, GameView},
    nexus_downloads::{is_active, Download},
};
pub(super) use actions::handle_action;
use peligames_addon_kit::native_ui::{Category, Choice, Control, Section, StatusTone, Subpage as UiSubpage};
use serde_json::Value;

/// Cards drawn at once: a collection can queue many more files.
const SHOWN: usize = 24;

/// The downloads of this game, newest first, without the ones taken off the list.
pub(super) fn filter_game_downloads<'a>(downloads: &'a [Download], game: &GameView) -> Vec<&'a Download> {
    let domain = effective_domain(game);
    downloads
        .iter()
        .rev()
        .filter(|download| download.status != "cancelled")
        .filter(|download| match &download.game_id {
            Some(id) => id == &game.id,
            None => !domain.is_empty() && download.domain.eq_ignore_ascii_case(&domain),
        })
        .collect()
}

fn status_label(t: &UiText, status: &str) -> &'static str {
    match status {
        "preparing" => t.pick("Preparando", "Preparing"),
        "queued" => t.pick("Na fila", "Queued"),
        "downloading" => t.pick("Baixando", "Downloading"),
        "pausing" => t.pick("Parando", "Stopping"),
        "paused" => t.pick("Parado", "Stopped"),
        "authorizing" => t.pick("Aguardando navegador", "Waiting for browser"),
        "waiting" => t.pick("Aguardando arquivo", "Waiting for file"),
        "verifying" => t.pick("Verificando arquivo", "Verifying archive"),
        "importing" => t.pick("Importando", "Importing"),
        "installing" => t.pick("Instalando", "Installing"),
        "imported" => t.pick("Baixado, falta instalar", "Downloaded, not installed"),
        "installed" => t.pick("Instalado", "Installed"),
        "error" => t.pick("Erro", "Error"),
        _ => t.pick("Em andamento", "Processing"),
    }
}

fn truncate_chars(text: &str, max_chars: usize) -> String {
    let mut out: String = text.chars().take(max_chars).collect();
    if text.chars().count() > max_chars {
        out.push('…');
    }
    out
}

fn bounded_action_id(prefix: &str, sid: &str, msid: Option<&str>) -> String {
    if let Some(m) = msid {
        let candidate = format!("{prefix}.{sid}.{m}");
        if candidate.len() <= 160 {
            return candidate;
        }
    }
    let short_sid: String = sid
        .chars()
        .take(160usize.saturating_sub(prefix.len() + 1))
        .collect();
    format!("{prefix}.{short_sid}")
}

pub(super) fn category(t: &UiText, game: &GameView, downloads: &[Download]) -> Category {
    let downloads = filter_game_downloads(downloads, game);
    let active = downloads.iter().filter(|download| is_active(&download.status)).count();
    let mut queue: Vec<Control> = downloads.iter().take(SHOWN).map(|download| card(t, game, download)).collect();
    if queue.is_empty() {
        queue.push(Control::Callout {
            icon: "download".into(),
            title: t.pick("Nenhum download para este jogo", "No downloads for this game").into(),
            subtitle: t
                .pick(
                    "O que você baixar pelo catálogo ou pelo site do Nexus aparece aqui.",
                    "What you download from the catalog or the Nexus site shows up here.",
                )
                .into(),
            items: Vec::new(),
            actions: Vec::new(),
        });
    } else if let Some(hidden) = downloads.len().checked_sub(SHOWN).filter(|hidden| *hidden > 0) {
        queue.push(text(&format!("{} {hidden}", t.pick("Outros downloads na lista:", "Other downloads in the list:"))));
    }
    let label = if active > 0 { format!("Downloads ({active})") } else { "Downloads".into() };
    Category {
        hide_header: true,
        ..controls::category(
            "downloads",
            &label,
            "download",
            "",
            vec![section("", queue), section(t.pick("Baixar pelo site", "Download from the site"), sources(t))],
        )
    }
}

/// How files downloaded on the site reach the queue.
fn sources(t: &UiText) -> Vec<Control> {
    let mut rows = Vec::new();
    if !api::nxm_handler_registered() {
        rows.push(site_links::row(t));
    }
    rows.push(row(
        t.pick("Pegar sozinho os arquivos da pasta Downloads", "Pick up files from the Downloads folder"),
        t.pick(
            "Quando o navegador terminar de baixar um arquivo desta fila, ele entra aqui sem você fazer nada.",
            "When the browser finishes a file of this queue, it comes in here on its own.",
        ),
        vec![switch("dl.watch", api::watch_enabled(), true)],
    ));
    rows.push(row(
        t.pick("Site do Nexus Mods", "Nexus Mods site"),
        t.pick(
            "Na página do mod, use \"Mod Manager Download\" para mandar o arquivo a este jogo.",
            "On the mod's page, use \"Mod Manager Download\" to send the file to this game.",
        ),
        vec![Control::Link {
            label: t.pick("Abrir o Nexus Mods", "Open Nexus Mods").into(),
            url: "https://www.nexusmods.com/".into(),
        }],
    ));
    rows
}

fn card(t: &UiText, game: &GameView, download: &Download) -> Control {
    let entry = download.mod_entry_id.as_ref().and_then(|id| game.mods.iter().find(|item| &item.id == id));
    let status = if entry.is_some_and(|item| item.installed) { "installed" } else { download.status.as_str() };
    let (icon, tone) = match status {
        "installed" | "imported" => ("connection-check", StatusTone::Success),
        "error" => ("hub-info", StatusTone::Danger),
        _ => ("download", StatusTone::Accent),
    };
    let name = truncate_chars(&download.name, 160);
    let mut subtitle = status_label(t, status).to_string();
    if is_kept(download) {
        subtitle = format!("{subtitle} · {}", amount(t, download));
    }
    let mut body = Vec::new();
    if is_working(&download.status) {
        body.push(progress(t, download));
    }
    if let Some(error) = &download.error {
        body.push(text(&truncate_chars(error, 280)));
    }
    Control::StatusCard {
        icon: icon.into(),
        tone,
        title: match download.collection.as_deref().filter(|name| !name.trim().is_empty()) {
            Some(collection) => format!("{name} · {}", truncate_chars(collection, 60)),
            None => name,
        },
        subtitle,
        body,
        actions: card_actions(t, game, download),
    }
}

/// Something is happening now, as opposed to waiting for its turn or for the person.
fn is_working(status: &str) -> bool {
    matches!(status, "preparing" | "downloading" | "pausing" | "verifying" | "importing" | "installing")
}

/// Stopped with part of the file on the disk.
fn is_kept(download: &Download) -> bool {
    matches!(download.status.as_str(), "paused" | "error" | "authorizing")
        && download.received > 0
        && download.mod_entry_id.is_none()
}

fn localized_size(t: &UiText, bytes: u64) -> String {
    format_bytes(bytes).replace('.', t.pick(",", "."))
}

fn amount(t: &UiText, download: &Download) -> String {
    let received = localized_size(t, download.received);
    match download.total {
        Some(total) => format!("{received} / {}", localized_size(t, total)),
        None => received,
    }
}

/// How much has arrived, and the percentage with the speed. Only a download has them.
fn progress(t: &UiText, download: &Download) -> Control {
    if download.status != "downloading" {
        return Control::Progress { label: String::new(), detail: String::new(), current: 0, total: 0 };
    }
    let (current, total) = (download.received, download.total.unwrap_or_default());
    let percent = (total > 0).then(|| format!("{}%", current.min(total) * 100 / total));
    let speed = download.speed.map(|speed| format!("{}/s", localized_size(t, speed)));
    let detail = percent.into_iter().chain(speed).collect::<Vec<_>>().join(" · ");
    Control::Progress { label: amount(t, download), detail, current, total }
}

fn card_actions(t: &UiText, game: &GameView, download: &Download) -> Vec<Control> {
    let sid = safe_id(&download.id);
    let status = download.status.as_str();
    let id = |action: &str, target: Option<&str>| bounded_action_id(&format!("dl.{action}"), &sid, target);
    let mut actions = Vec::new();
    if status == "waiting" && download.game_id.is_none() {
        let start = id("start", Some(&safe_id(&game.id)));
        actions.push(button(&start, t.pick("Baixar para este jogo", "Download for this game"), true));
    }
    let never_started =
        status == "error" && download.file_id > 0 && download.received == 0 && download.mod_entry_id.is_none();
    let kept = is_kept(download);
    if kept && status != "authorizing" {
        actions.push(button(&id("resume", None), t.pick("Continuar", "Resume"), true));
    }
    if status == "authorizing" || never_started {
        actions.push(button(&id("open_browser", None), t.pick("Abrir no navegador", "Open in browser"), true));
    }
    if status == "authorizing" {
        actions.push(Control::FilePicker {
            id: id("import_manual", None),
            label: t.pick("Já baixei: escolher arquivo", "Already downloaded: choose file").into(),
            hint: String::new(),
            extensions: api::archive_formats(),
            directory: false,
            enabled: true,
        });
    }
    if let Some(requirements) = download.requirements.as_ref().filter(|list| !list.items.is_empty() || list.error.is_some()) {
        let label = t.pick("Requisitos", "Requirements");
        let label = match requirements.items.len() {
            0 => label.into(),
            count => format!("{label} ({count})"),
        };
        actions.push(button(&id("reqs", None), &label, true));
    }
    if let Some(item) = download.mod_entry_id.as_ref().and_then(|id| game.mods.iter().find(|item| &item.id == id)) {
        let target = safe_id(&item.id);
        if !item.installed {
            actions.push(button(&id("install", Some(&target)), t.pick("Instalar", "Install"), !game.running));
        }
        actions.push(button(&id("view_mod", Some(&target)), t.pick("Ver mod", "View mod"), true));
    }
    if matches!(status, "queued" | "authorizing" | "waiting" | "downloading" | "paused" | "error") {
        let stopped = matches!(status, "paused" | "error");
        actions.push(Control::Button {
            id: id("cancel", None),
            label: if stopped { t.pick("Tirar da lista", "Remove from list") } else { t.pick("Cancelar", "Cancel") }.into(),
            enabled: true,
            danger: !stopped,
            confirmation: (stopped && kept).then(|| {
                t.pick("Isto apaga a parte que já foi baixada.", "This deletes the part already downloaded.").into()
            }),
        });
    }
    actions
}

pub(super) fn requirements_subpage(
    t: &UiText,
    game: &GameView,
    title: &str,
    domain: &str,
    mod_id: u64,
    requirements: &Value,
) -> UiSubpage {
    let mut sections = Vec::new();
    if !domain.is_empty() && mod_id > 0 {
        sections.push(Section {
            title: String::new(),
            columns: false,
            controls: vec![Control::Inline {
                controls: vec![Control::Link {
                    label: t.pick("Abrir página no Nexus", "Open on Nexus").into(),
                    url: format!("https://www.nexusmods.com/{domain}/mods/{mod_id}"),
                }],
            }],
        });
    }
    sections.push(requirements_section(t, game, requirements, domain));
    UiSubpage {
        title: format!("{}: {title}", t.pick("Requisitos", "Requirements")),
        subtitle: game.name.clone(),
        breadcrumbs: vec![
            Choice {
                value: "dialog.close".into(),
                label: "Downloads".into(),
            },
            Choice {
                value: String::new(),
                label: truncate_chars(title, 60),
            },
        ],
        back_id: "dialog.close".into(),
        back_label: t.pick("Voltar", "Back").into(),
        fullscreen: false,
        sections,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_download_says_its_percentage_and_speed() {
        let mut download = Download {
            id: "a".into(), domain: "skyrimspecialedition".into(), mod_id: 1, file_id: 1, game_id: None, name: "sound.zip".into(),
            status: "downloading".into(), received: 512 << 20, speed: Some(3 << 20), total: Some(2 << 30), error: None,
            requirements: None, auto_install: false, mod_entry_id: None, collection: None,
        };
        let shown = |download: &Download| match progress(&UiText::from_lang("pt-BR"), download) {
            Control::Progress { label, detail, .. } => (label, detail),
            _ => unreachable!(),
        };
        assert_eq!(shown(&download), ("512,0 MB / 2,00 GB".into(), "25% · 3,0 MB/s".into()));
        (download.total, download.speed) = (None, None);
        assert_eq!(shown(&download), ("512,0 MB".into(), String::new()));
        assert!(is_working("importing") && !is_working("queued") && !is_working("waiting"));
    }
}
