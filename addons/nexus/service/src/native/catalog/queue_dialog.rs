//! Inline download selection page ("Selecionar mods para baixar" with main radio + optional checkboxes + external links).
use super::browse::effective_domain;
use super::plain_text::plain_text;
use super::queue_graph::{build_queue, partition_queue_files, MAX_QUEUE_FILES};
use crate::commands::api::{self, GameView};
use crate::native::{
    rpc_err,
    state::{DetailDraft, QueueDraft, QueueEntryState, Subpage},
    Service, UiText,
};
use peligames_addon_kit::{
    native_ui::{Control, Section, Subpage as UiSubpage},
    protocol::RpcError,
};
use serde_json::{json, Value};

pub(crate) fn subpage(t: &UiText, game: &GameView, draft: &QueueDraft) -> UiSubpage {
    let mut controls = Vec::new();
    let domain = effective_domain(game);
    if let Some(root) = draft.entries.first() {
        controls.push(heading(t.pick("Arquivos principais", "Main files")));
        match choice_rows(t, draft, root, !game.running) {
            FileChoices::Managed { main, optional } => {
                controls.extend(main);
                if !optional.is_empty() {
                    controls.push(heading(t.pick("Arquivos opcionais", "Optional files")));
                    controls.extend(optional);
                }
            }
            FileChoices::Manual(reason) => {
                controls.push(manual_row(t, &domain, root.mod_id, String::new(), reason));
            }
        }
    }
    if draft.entries.len() > 1 || !draft.external.is_empty() || !draft.warnings.is_empty() {
        controls.push(heading(t.pick("Requisitos", "Requirements")));
        if !draft.warnings.is_empty() {
            controls.push(Control::Text {
                label: String::new(),
                text: t
                    .pick(
                        "Alguns requisitos precisam ser conferidos na página do mod.",
                        "Check the mod page for requirements that could not be verified.",
                    )
                    .into(),
            });
        }
        for entry in draft.entries.iter().skip(1) {
            let name = plain_text(&entry.name);
            let heading = if entry.required || entry.installed {
                Control::Text {
                    label: name,
                    text: String::new(),
                }
            } else {
                Control::Check {
                    id: format!("queue.toggle.{}", entry.mod_id),
                    label: name,
                    hint: String::new(),
                    checked: entry.checked,
                    enabled: !game.running,
                }
            };
            let (heading, body) = match choice_rows(t, draft, entry, !game.running) {
                FileChoices::Managed { mut main, optional } => {
                    if !optional.is_empty() {
                        main.push(Control::Text {
                            label: t.pick("Arquivos opcionais", "Optional files").into(),
                            text: String::new(),
                        });
                        main.extend(optional);
                    }
                    (heading, main)
                }
                FileChoices::Manual(reason) => (
                    manual_row(t, &domain, entry.mod_id, plain_text(&entry.name), reason),
                    Vec::new(),
                ),
            };
            controls.push(Control::FormCard {
                heading: Box::new(heading),
                badge: if entry.installed {
                    t.pick("Já instalado", "Already installed")
                } else if !entry.required {
                    t.pick("Opcional", "Optional")
                } else {
                    ""
                }
                .into(),
                body,
            });
        }
        for entry in &draft.external {
            controls.push(Control::FormCard {
                heading: Box::new(Control::Text {
                    label: plain_text(&entry.name),
                    text: String::new(),
                }),
                badge: if entry.installed {
                    t.pick("Já instalado", "Already installed")
                } else {
                    t.pick("Externo", "External")
                }
                .into(),
                body: if entry.installed {
                    Vec::new()
                } else {
                    entry
                        .url
                        .iter()
                        .map(|url| Control::Link {
                            label: if entry.kind == "guide" {
                                t.pick("Abrir guia", "Open guide")
                            } else {
                                t.pick("Ver requisito", "View requirement")
                            }
                            .into(),
                            url: url.clone(),
                        })
                        .collect()
                },
            });
        }
    }

    let (files, complete) = selection(draft);
    let total = files.len();
    if total > MAX_QUEUE_FILES {
        controls.push(Control::Text {
            label: t
                .pick(
                    "Limite máximo de 16 arquivos por fila.",
                    "Max 16 files per batch.",
                )
                .into(),
            text: String::new(),
        });
    }
    controls.push(Control::PageFooter {
        actions: vec![Control::ToolButton {
            id: "queue.start.primary".into(),
            icon: "download".into(),
            label: format!(
                "{} ({total})",
                t.pick("Baixar selecionados", "Download selected")
            ),
            active: true,
            enabled: !game.running && complete && (1..=MAX_QUEUE_FILES).contains(&total),
        }],
    });

    UiSubpage {
        back_id: "queue.back".into(),
        back_label: t.pick("Voltar ao mod", "Back to mod").into(),
        fullscreen: true,
        sections: vec![Section {
            controls,
            ..Default::default()
        }],
        ..Default::default()
    }
}

fn heading(text: &str) -> Control {
    Control::Heading { text: text.into() }
}

enum FileChoices {
    Managed {
        main: Vec<Control>,
        optional: Vec<Control>,
    },
    Manual(String),
}

fn manual_row(t: &UiText, domain: &str, mod_id: u64, label: String, reason: String) -> Control {
    Control::Row {
        label,
        text: reason,
        controls: vec![super::files::manual_link(t, domain, mod_id)],
    }
}

fn choice_rows(
    t: &UiText,
    draft: &QueueDraft,
    entry: &QueueEntryState,
    enabled: bool,
) -> FileChoices {
    if entry.installed && entry.details.is_none() {
        return FileChoices::Managed {
            main: Vec::new(),
            optional: Vec::new(),
        };
    }
    let (main, optional) = entry_files(entry);
    if main.is_empty() && optional.is_empty() {
        let reason = if entry
            .details
            .as_ref()
            .is_some_and(|details| details["supports_vortex"].as_bool() == Some(false))
        {
            t.pick(
                "O autor não oferece download pelo gerenciador. Veja os arquivos e as instruções no Nexus.",
                "The author doesn't offer manager downloads. See the files and instructions on Nexus.",
            )
        } else if let Some(error) = &entry.error {
            error
        } else {
            t.pick(
                "Nenhum arquivo compatível com o gerenciador foi listado. Confira as opções no Nexus.",
                "No manager-compatible files were listed. Check the options on Nexus.",
            )
        };
        return FileChoices::Manual(reason.into());
    }
    let picked = draft.optional_files.get(&entry.mod_id);
    let rows = |files: Vec<Value>, principal: bool| {
        files
            .iter()
            .filter_map(|file| {
                let fid = file["file_id"].as_u64().filter(|id| *id != 0)?;
                let checked = if principal {
                    entry.checked && entry.selected_file == Some(fid)
                } else {
                    picked.is_some_and(|ids| ids.contains(&fid))
                };
                Some(Control::CheckRow {
                    id: format!(
                        "queue.pick.{}.{mod_id}.{fid}.primary",
                        if principal { "main" } else { "extra" },
                        mod_id = entry.mod_id
                    ),
                    label: plain_text(file["name"].as_str().unwrap_or(t.pick("Arquivo", "File"))),
                    detail: String::new(),
                    description: String::new(),
                    metadata: super::files::metadata(t, file),
                    checked,
                    enabled: enabled && !(principal && (checked || entry.installed)),
                })
            })
            .collect()
    };
    FileChoices::Managed {
        main: rows(main, true),
        optional: rows(optional, false),
    }
}

fn entry_files(entry: &QueueEntryState) -> (Vec<Value>, Vec<Value>) {
    let files = entry
        .details
        .as_ref()
        .and_then(|details| details["files"].as_array())
        .map_or(&[][..], Vec::as_slice);
    partition_queue_files(files, entry.selected_file)
}

fn selection(draft: &QueueDraft) -> (Vec<(u64, u64)>, bool) {
    let mut primary = Vec::new();
    let mut optional = Vec::new();
    let mut complete = true;
    for entry in &draft.entries {
        let (main, extras) = entry_files(entry);
        let manual_only = entry.details.is_some() && main.is_empty() && extras.is_empty();
        if entry.checked && !entry.installed && !manual_only {
            if let Some(fid) = entry.selected_file.filter(|fid| {
                entry.error.is_none() && main.iter().any(|f| f["file_id"].as_u64() == Some(*fid))
            }) {
                primary.push((entry.mod_id, fid));
            } else {
                complete = false;
            }
        }
        if let Some(picked) = draft.optional_files.get(&entry.mod_id) {
            for fid in extras
                .iter()
                .filter_map(|file| file["file_id"].as_u64())
                .filter(|fid| picked.contains(fid))
            {
                optional.push((entry.mod_id, fid));
            }
        }
    }
    primary.extend(optional);
    (primary, complete)
}

/// One file and nothing around it: the choice of files has nothing to ask.
fn nothing_to_choose(draft: &QueueDraft) -> bool {
    let [root] = draft.entries.as_slice() else {
        return false;
    };
    let (main, optional) = entry_files(root);
    main.len() == 1
        && optional.is_empty()
        && draft.external.is_empty()
        && draft.warnings.is_empty()
        && selection(draft).1
}

/// Shows the choice of files, or downloads right away when there is no choice.
pub(super) fn open(svc: &mut Service, game_id: &str, draft: QueueDraft, t: &UiText) -> Result<Option<Value>, RpcError> {
    if nothing_to_choose(&draft) {
        return enqueue(svc, game_id, &draft, t);
    }
    svc.state.subpage = Some(Subpage::DownloadQueue(draft));
    Ok(Some(json!({ "ok": true })))
}

fn enqueue(svc: &mut Service, game_id: &str, draft: &QueueDraft, t: &UiText) -> Result<Option<Value>, RpcError> {
    let game = svc
        .rt
        .block_on(api::get_game(game_id))
        .map_err(|e| rpc_err(&e))?
        .ok_or_else(|| rpc_err(t.pick("Jogo não encontrado.", "Game not found.")))?;
    let domain = effective_domain(&game);
    let (files, complete) = selection(draft);
    if game.running || !complete || !(1..=MAX_QUEUE_FILES).contains(&files.len()) {
        return Err(rpc_err(t.pick(
            "Confira os arquivos principais e o limite da fila antes de baixar.",
            "Check the main files and queue limit before downloading.",
        )));
    }
    let files = files.into_iter().map(|(mod_id, file_id)| (domain.clone(), mod_id, file_id)).collect();
    svc.rt.block_on(api::queue_downloads(game_id, files)).map_err(|e| rpc_err(&e))?;
    svc.state.subpage = None;
    svc.state.pending_select_category = Some("downloads".into());
    svc.state.note = Some(
        t.pick(
            "Download iniciado. Quando terminar, é só instalar.",
            "Download started. Install it when it finishes.",
        )
        .into(),
    );
    Ok(Some(json!({ "ok": true })))
}

pub(crate) fn handle_action(
    svc: &mut Service,
    game_id: &str,
    id: &str,
    val: &str,
    t: &UiText,
) -> Result<Option<Value>, RpcError> {
    if id == "queue.back" {
        let Some(Subpage::DownloadQueue(q)) = svc.state.subpage.take() else {
            return Ok(Some(json!({ "ok": true })));
        };
        if q.return_to_detail {
            if let Some(root_details) = q.entries.first().and_then(|e| e.details.clone()) {
                svc.state.subpage = Some(Subpage::ModDetail(DetailDraft {
                    mod_id: q.mod_id,
                    details: root_details,
                    show_requirements: false,
                }));
                return Ok(Some(json!({ "ok": true })));
            }
        }
        svc.state.subpage = Some(Subpage::Catalog);
        return Ok(Some(json!({ "ok": true })));
    }

    if let Some(mid_str) = id.strip_prefix("queue.toggle.") {
        if let (Ok(mid), Some(Subpage::DownloadQueue(q))) =
            (mid_str.parse::<u64>(), &mut svc.state.subpage)
        {
            if let Some(entry) = q
                .entries
                .iter_mut()
                .find(|e| e.mod_id == mid && !e.required && !e.installed)
            {
                let checked = val == "true";
                q.checked_overrides.insert(mid, checked);
                entry.checked = checked;
            }
        }
        return Ok(Some(json!({ "ok": true })));
    }

    if let Some(choice) = id
        .strip_prefix("queue.pick.")
        .and_then(|choice| choice.strip_suffix(".primary"))
    {
        let Some((kind, file)) = choice.split_once('.') else {
            return Err(rpc_err(t.pick("Seleção inválida.", "Invalid selection.")));
        };
        let Some((mid, fid)) = file
            .split_once('.')
            .and_then(|(m, f)| Some((m.parse::<u64>().ok()?, f.parse::<u64>().ok()?)))
        else {
            return Err(rpc_err(t.pick("Seleção inválida.", "Invalid selection.")));
        };
        let Some(Subpage::DownloadQueue(q)) = svc.state.subpage.clone() else {
            return Ok(Some(json!({ "ok": true })));
        };
        let Some(entry) = q.entries.iter().find(|entry| entry.mod_id == mid) else {
            return Err(rpc_err(t.pick("Mod não encontrado.", "Mod not found.")));
        };
        let (main, extra) = entry_files(entry);
        let mut selected_files = q.selected_files;
        let mut optional_files = q.optional_files;
        let mut checked = q.checked_overrides;
        let contains = |files: &[Value]| {
            files
                .iter()
                .any(|file| file["file_id"].as_u64() == Some(fid))
        };
        match kind {
            "main" if val == "true" && !entry.installed && contains(&main) => {
                selected_files.insert(mid, fid);
                checked.insert(mid, true);
            }
            "extra" if contains(&extra) => {
                let files = optional_files.entry(mid).or_default();
                if val == "true" {
                    files.insert(fid);
                } else {
                    files.remove(&fid);
                }
            }
            _ => return Err(rpc_err(t.pick("Este arquivo não pode ser escolhido.", "This file can't be chosen."))),
        }
        let g = svc
            .rt
            .block_on(api::get_game(game_id))
            .map_err(|e| rpc_err(&e))?
            .ok_or_else(|| rpc_err(t.pick("Jogo não encontrado.", "Game not found.")))?;
        let domain = effective_domain(&g);
        let root_details = q
            .entries
            .first()
            .and_then(|e| e.details.clone())
            .ok_or_else(|| rpc_err("Detalhes do mod ausentes."))?;
        let rebuilt = build_queue(
            &svc.rt,
            &g,
            &domain,
            q.mod_id,
            root_details,
            q.initial_file_id,
            selected_files,
            optional_files,
            checked,
            q.return_to_detail,
        );
        svc.state.subpage = Some(Subpage::DownloadQueue(rebuilt));
        return Ok(Some(json!({ "ok": true })));
    }

    if id == "queue.start.primary" {
        let Some(Subpage::DownloadQueue(q)) = svc.state.subpage.clone() else {
            return Ok(Some(json!({ "ok": true })));
        };
        return enqueue(svc, game_id, &q, t);
    }

    Ok(None)
}

#[cfg(test)]
mod tests;
