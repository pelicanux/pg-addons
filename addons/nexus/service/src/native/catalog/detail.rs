//! Mod details view (fullscreen subpage): hero thumbnail, requirements & grouped files.
use super::browse::effective_domain;
use super::plain_text::plain_text;
use super::queue_graph::{build_queue, parse_nexus_mod_link};
use crate::commands::api::{self, GameView};
use crate::native::{
    rpc_err,
    state::{DetailDraft, Subpage},
    Service, UiText,
};
use peligames_addon_kit::native_ui::{Choice, Control, Section, Subpage as UiSubpage};
use serde_json::{json, Value};
use std::collections::BTreeMap;

pub(crate) fn subpage(t: &UiText, game: &GameView, draft: &DetailDraft) -> UiSubpage {
    let domain = effective_domain(game);
    let info = &draft.details["info"];
    let mod_name = info["name"].as_str().unwrap_or("Mod").to_string();
    let author = info["author"].as_str().unwrap_or("");
    let ver = info["version"].as_str().unwrap_or("");
    let image_url = info["picture_url"]
        .as_str()
        .and_then(super::browse::valid_https_media_url);

    let raw_desc = info["description"]
        .as_str()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| info["summary"].as_str())
        .unwrap_or("");
    let clean_desc = plain_text(raw_desc);
    let req_items = draft.details["requirements"]["items"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let files = draft.details["files"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let (main_files, optional_files) = super::queue_graph::partition_queue_files(&files, None);
    let manager_available = !main_files.is_empty() || !optional_files.is_empty();

    let mut sections = vec![Section {
        title: String::new(),
        columns: false,
        controls: {
            let mut hero_controls = vec![Control::MediaHero {
                title: mod_name.clone(),
                subtitle: if ver.is_empty() {
                    author.to_string()
                } else {
                    format!("{author} · {ver}")
                },
                hint: String::new(),
                image_url,
                actions: Vec::new(),
            }];
            if !clean_desc.is_empty() {
                let mut end = clean_desc.len().min(8_192);
                while !clean_desc.is_char_boundary(end) {
                    end -= 1;
                }
                let bounded = clean_desc[..end].to_owned();
                hero_controls.push(Control::Text {
                    label: String::new(),
                    text: bounded,
                });
            }
            hero_controls.push(Control::PageFooter {
                actions: vec![
                    Control::Link {
                        label: t.pick("Página do mod", "Mod page").into(),
                        url: format!("https://www.nexusmods.com/{domain}/mods/{}", draft.mod_id),
                    },
                    Control::ToolButton {
                        id: "catalog.detail.toggle_reqs".into(),
                        icon: "hub-puzzle".into(),
                        label: if req_items.is_empty() {
                            t.pick("Requisitos", "Requirements").into()
                        } else {
                            format!(
                                "{} ({})",
                                t.pick("Requisitos", "Requirements"),
                                req_items.len()
                            )
                        },
                        enabled: true,
                        active: false,
                    },
                    if manager_available {
                        Control::ToolButton {
                            id: "catalog.detail.download.primary".into(),
                            icon: "download".into(),
                            label: t.pick("Baixar", "Download").into(),
                            enabled: !game.running,
                            active: true,
                        }
                    } else {
                        super::files::manual_link(t, &domain, draft.mod_id)
                    },
                ],
            });
            hero_controls
        },
    }];

    if draft.show_requirements {
        let mut controls = vec![Control::Text {
            label: mod_name.clone(),
            text: String::new(),
        }];
        controls.extend(
            requirements_section(t, game, &draft.details["requirements"], &domain).controls,
        );
        sections[0].controls.push(Control::Dialog {
            title: t.pick("Requisitos", "Requirements").into(),
            icon: "hub-puzzle".into(),
            close_id: "catalog.detail.close_reqs".into(),
            close_label: t.pick("Fechar", "Close").into(),
            wide: false,
            controls,
            footer: Vec::new(),
        });
    }

    sections.push(super::files::detail_section(
        t,
        game,
        draft.mod_id,
        &draft.details,
        &files,
        manager_available,
    ));

    UiSubpage {
        title: mod_name.clone(),
        subtitle: game.name.clone(),
        breadcrumbs: vec![
            Choice {
                value: "catalog.close".into(),
                label: t.pick("Biblioteca", "Library").into(),
            },
            Choice {
                value: "catalog.close".into(),
                label: game.name.clone(),
            },
            Choice {
                value: "catalog.back".into(),
                label: t.pick("Catálogo Nexus", "Nexus Catalog").into(),
            },
            Choice {
                value: String::new(),
                label: mod_name,
            },
        ],
        back_id: "catalog.back".into(),
        back_label: t.pick("Voltar ao catálogo", "Back to catalog").into(),
        fullscreen: true,
        sections,
    }
}

pub(crate) fn requirements_section(
    t: &UiText,
    game: &GameView,
    requirements: &Value,
    game_domain: &str,
) -> Section {
    let items = requirements["items"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let complete = requirements["complete"].as_bool().unwrap_or(true);
    let err = requirements["error"].as_str();
    let mut controls = Vec::new();
    if !complete || err.is_some_and(|e| !e.is_empty()) {
        controls.push(Control::Text {
            label: String::new(),
            text: t.pick(
                "Não foi possível confirmar todos os requisitos automaticamente. Confira a página do mod.",
                "Could not verify all requirements automatically. Check the mod page.",
            )
            .into(),
        });
    } else if items.is_empty() {
        controls.push(Control::Text {
            label: String::new(),
            text: t
                .pick("Nenhum requisito adicional.", "No additional requirements.")
                .into(),
        });
    }

    for item in items {
        let name = plain_text(item["name"].as_str().unwrap_or("Requisito"));
        let notes = plain_text(item["notes"].as_str().unwrap_or(""));
        let kind = item["kind"].as_str().unwrap_or("external");
        let url = item["url"].as_str().filter(|u| u.starts_with("https://"));
        let target = if kind == "nexus" {
            url.and_then(parse_nexus_mod_link)
        } else {
            None
        };
        let mut row_btns = Vec::new();
        if let Some(u) = url {
            row_btns.push(Control::Link {
                label: if kind == "guide" {
                    t.pick("Abrir guia", "Open guide").into()
                } else if kind == "external" {
                    t.pick("Baixar externamente", "External download").into()
                } else {
                    t.pick("Ver mod", "View mod").into()
                },
                url: u.to_string(),
            });
        }
        if let Some((ref dom, id)) = target {
            if dom == game_domain {
                let local = game
                    .mods
                    .iter()
                    .find(|m| m.domain.as_deref() == Some(dom) && m.mod_id == Some(id));
                let detected = game.detected_mods.iter().any(|d| d.mod_id == Some(id));
                if let Some(lm) = local {
                    if !lm.installed {
                        row_btns.push(Control::Button {
                            id: format!("mods.install.{}", crate::native::safe_id(&lm.id)),
                            label: t.pick("Instalar", "Install").into(),
                            enabled: !game.running,
                            danger: false,
                            confirmation: None,
                        });
                    } else if !lm.enabled {
                        row_btns.push(Control::Button {
                            id: format!("mods.enable_req.{}", crate::native::safe_id(&lm.id)),
                            label: t.pick("Ativar", "Enable").into(),
                            enabled: !game.running,
                            danger: false,
                            confirmation: None,
                        });
                    }
                } else if !detected {
                    row_btns.push(Control::Button {
                        id: format!("catalog.open_mod.{id}"),
                        label: t.pick("Baixar no Nexus", "Download on Nexus").into(),
                        enabled: !game.running,
                        danger: false,
                        confirmation: None,
                    });
                }
            }
        }
        controls.push(Control::Row {
            label: name,
            text: notes,
            controls: row_btns,
        });
    }

    Section {
        title: t.pick("Requisitos", "Requirements").into(),
        columns: false,
        controls,
    }
}

pub(crate) fn handle_action(
    svc: &mut Service,
    game_id: &str,
    id: &str,
    t: &UiText,
) -> Result<Option<Value>, peligames_addon_kit::protocol::RpcError> {
    if matches!(
        id,
        "catalog.detail.toggle_reqs" | "catalog.detail.close_reqs"
    ) {
        if let Some(Subpage::ModDetail(draft)) = &mut svc.state.subpage {
            draft.show_requirements = id == "catalog.detail.toggle_reqs";
        }
        return Ok(Some(json!({ "ok": true })));
    }
    if id == "catalog.detail.download.primary" || id.starts_with("catalog.detail.file.") {
        let file_id = id
            .strip_prefix("catalog.detail.file.")
            .and_then(|s| s.parse::<u64>().ok());
        let Some(Subpage::ModDetail(draft)) = svc.state.subpage.clone() else {
            return Ok(Some(json!({ "ok": true })));
        };
        let g = svc
            .rt
            .block_on(api::get_game(game_id))
            .map_err(|e| rpc_err(&e))?
            .ok_or_else(|| rpc_err(t.pick("Jogo não encontrado.", "Game not found.")))?;
        let domain = effective_domain(&g);
        let mut optional = BTreeMap::new();
        if let Some(fid) = file_id {
            let files = draft.details["files"]
                .as_array()
                .cloned()
                .unwrap_or_default();
            let (_, add) = super::queue_graph::partition_queue_files(&files, Some(fid));
            if add.iter().any(|f| f["file_id"].as_u64() == Some(fid)) {
                optional.insert(draft.mod_id, [fid].into_iter().collect());
            }
        }
        let q = build_queue(
            &svc.rt,
            &g,
            &domain,
            draft.mod_id,
            draft.details,
            file_id,
            BTreeMap::new(),
            optional,
            BTreeMap::new(),
            true,
        );
        return super::queue_dialog::open(svc, game_id, q, t);
    }
    Ok(None)
}
