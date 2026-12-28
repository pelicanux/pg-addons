//! Bethesda savegames dialog: screenshot preview, missing plugin checks, sync plugins, delete & transfer between profiles.
use crate::commands::api::{self, GameView};
use crate::native::{
    Service, UiText, rpc_err, safe_id,
    state::{SavesDraft, Subpage, TransferDraft},
};
use peligames_addon_kit::native_ui::{Choice, Control, Section, Subpage as UiSubpage, SwitchStyle};
use serde_json::{Value, json};
use std::{collections::BTreeSet, path::Path};

pub(crate) fn subpage(t: &UiText, game: &GameView, view: &Value, draft: &SavesDraft) -> UiSubpage {
    let dir = view["dir"].as_str().unwrap_or("");
    let own = view["own"].as_bool().unwrap_or(false);
    let saves = view["saves"].as_array().cloned().unwrap_or_default();
    let others = view["others"].as_array().cloned().unwrap_or_default();
    let errors = view["errors"].as_array().cloned().unwrap_or_default();

    let mut top_btns = vec![Control::Button {
        id: "saves.open_folder".into(),
        label: t.pick("Abrir pasta dos saves", "Open saves folder").into(),
        enabled: !dir.is_empty(),
        danger: false,
        confirmation: None,
    }];
    for o in &others {
        let oid = o["id"].as_str();
        let oname = o["name"].as_str().unwrap_or(t.pick("Perfil", "Profile"));
        let count = o["count"].as_u64().unwrap_or(0);
        let tid = oid.map(safe_id).unwrap_or_else(|| "shared".into());
        top_btns.push(Control::Button {
            id: format!("saves.transfer_from.{tid}"),
            label: format!("{} {oname} ({count})", t.pick("Trazer de", "Transfer from")),
            enabled: !game.running && count > 0,
            danger: false,
            confirmation: None,
        });
    }

    let mut sections = vec![Section {
        title: String::new(),
        columns: false,
        controls: vec![
            Control::Text {
                label: String::new(),
                text: if own {
                    t.pick("Este perfil tem saves só dele.", "This profile has its own saves.")
                } else {
                    t.pick("Este perfil usa os mesmos saves do jogo.", "This profile uses the game's shared saves.")
                }
                .into(),
            },
            Control::Inline { controls: top_btns },
        ],
    }];

    if let Some(tr) = &draft.transfer {
        let mut tr_controls = Vec::new();
        for sv in &tr.saves {
            let file = sv["file"].as_str().unwrap_or("");
            let ch = sv["character"].as_str().unwrap_or(file);
            let lvl = sv["level"].as_u64().unwrap_or(0);
            let loc = sv["location"].as_str().unwrap_or("");
            let sid = safe_id(file);
            tr_controls.push(Control::Check {
                id: format!("saves.transfer_pick.{sid}"),
                label: format!("{ch} · {} {lvl} · {loc}", t.pick("Nível", "Level")),
                hint: file.to_string(),
                checked: tr.chosen.contains(file),
                enabled: !game.running,
            });
        }
        tr_controls.push(Control::Switch {
            appearance: SwitchStyle::Rail,
            id: "saves.transfer_keep".into(),
            label: t.pick("Manter na origem (copiar em vez de mover)", "Keep source (copy instead of move)").into(),
            hint: String::new(),
            enabled: !game.running,
            checked: tr.keep,
            on: "true".into(),
            off: "false".into(),
        });
        tr_controls.push(Control::Inline {
            controls: vec![
                Control::Button {
                    id: "saves.transfer_confirm.primary".into(),
                    label: if tr.keep {
                        t.pick("Copiar selecionados", "Copy selected").into()
                    } else {
                        t.pick("Mover selecionados", "Move selected").into()
                    },
                    enabled: !game.running && !tr.chosen.is_empty(),
                    danger: false,
                    confirmation: None,
                },
                Control::Button {
                    id: "saves.transfer_cancel".into(),
                    label: t.pick("Cancelar", "Cancel").into(),
                    enabled: true,
                    danger: false,
                    confirmation: None,
                },
            ],
        });
        sections.push(Section {
            title: format!("{}: {}", t.pick("Trazer saves de", "Transfer from"), tr.from_name),
            columns: false,
            controls: tr_controls,
        });
    }

    let mut save_controls = Vec::new();
    for sv in saves {
        let file = sv["file"].as_str().unwrap_or("");
        let ch = sv["character"].as_str().filter(|s| !s.is_empty()).unwrap_or(file);
        let lvl = sv["level"].as_u64().unwrap_or(0);
        let loc = sv["location"].as_str().unwrap_or("");
        let play = sv["playtime"].as_str().unwrap_or("");
        let num = sv["number"].as_u64().unwrap_or(0);
        let missing: Vec<&str> = sv["missing"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
        let plugins: Vec<&str> = sv["plugins"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
        let sid = safe_id(file);
        let is_open = draft.open_save.as_deref() == Some(file);

        let mut line = format!("{} {lvl} · {loc} · {play} · #{num}", t.pick("Nível", "Level"));
        if !missing.is_empty() {
            line.push_str(&format!("\n{}: {}", t.pick("Plugins ausentes", "Missing plugins"), missing.join(", ")));
        }

        save_controls.push(Control::Row {
            label: ch.to_string(),
            text: line,
            controls: vec![Control::Button {
                id: format!("saves.expand.{sid}"),
                label: if is_open { t.pick("Recolher", "Collapse") } else { t.pick("Detalhes", "Details") }.into(),
                enabled: true,
                danger: false,
                confirmation: None,
            }],
        });

        if is_open {
            if let Some((sfile, shot_uri)) = &draft.shot {
                if sfile == file && !shot_uri.is_empty() {
                    save_controls.push(Control::MediaHero {
                        title: file.to_string(),
                        subtitle: ch.to_string(),
                        hint: String::new(),
                        image_url: Some(shot_uri.clone()),
                        actions: Vec::new(),
                    });
                }
            }
            if !plugins.is_empty() {
                save_controls.push(Control::Text {
                    label: t.pick("Plugins no save", "Save plugins").into(),
                    text: plugins.join(", "),
                });
            }
            save_controls.push(Control::Inline {
                controls: vec![
                    Control::Button {
                        id: format!("saves.restore.{sid}"),
                        label: t.pick("Usar os plugins deste save", "Use this save's plugins").into(),
                        enabled: !game.running,
                        danger: false,
                        confirmation: None,
                    },
                    Control::Button {
                        id: format!("saves.delete.{sid}"),
                        label: if draft.confirming_delete.as_deref() == Some(file) {
                            t.pick("Confirmar exclusão do save", "Confirm delete save").into()
                        } else {
                            t.pick("Excluir save", "Delete save").into()
                        },
                        enabled: !game.running,
                        danger: true,
                        confirmation: None,
                    },
                ],
            });
        }
    }

    if save_controls.is_empty() {
        save_controls.push(Control::Text {
            label: String::new(),
            text: t.pick("Nenhum save encontrado.", "No save files found.").into(),
        });
    }
    for err in errors {
        if let Some(s) = err.as_str() {
            save_controls.push(Control::Text { label: String::new(), text: s.to_string() });
        }
    }

    sections.push(Section {
        title: t.pick("Saves do jogo", "Game saves").into(),
        columns: false,
        controls: save_controls,
    });

    UiSubpage {
        title: t.pick("Saves do jogo", "Saves").into(),
        subtitle: game.name.clone(),
        breadcrumbs: vec![
            Choice { value: "dialog.close".into(), label: game.name.clone() },
            Choice { value: String::new(), label: "Saves".into() },
        ],
        back_id: "dialog.close".into(),
        back_label: t.pick("Fechar", "Close").into(),
        fullscreen: true,
        sections,
    }
}

pub(crate) fn handle_action(
    svc: &mut Service,
    game_id: &str,
    id: &str,
    val: &str,
    t: &UiText,
) -> Result<Option<Value>, peligames_addon_kit::protocol::RpcError> {
    if id == "saves.open" {
        svc.state.subpage = Some(Subpage::Saves(SavesDraft::default()));
        return Ok(Some(json!({ "ok": true })));
    }
    if id == "saves.open_folder" {
        if let Ok(v) = svc.rt.block_on(api::saves(game_id)) {
            if let Some(dir) = v["dir"].as_str() {
                api::open_folder(Path::new(dir)).map_err(|e| rpc_err(&e))?;
            }
        }
        return Ok(Some(json!({ "ok": true })));
    }
    if let Some(sid) = id.strip_prefix("saves.restore.") {
        if let Some(file) = resolve_save_file(svc, game_id, sid) {
            svc.rt.block_on(api::restore_save_plugins(game_id, &file)).map_err(|e| rpc_err(&e))?;
            svc.state.note = Some(
                t.pick("Pronto: os plugins ligados são os deste save.", "Done: the enabled plugins are the ones in this save.")
                    .into(),
            );
        }
        return Ok(Some(json!({ "ok": true })));
    }
    if let Some(sid) = id.strip_prefix("saves.expand.") {
        if let Some(file) = resolve_save_file(svc, game_id, sid) {
            let shot = svc.rt.block_on(api::save_screenshot(game_id, &file)).ok().filter(|s| !s.is_empty());
            if let Some(Subpage::Saves(d)) = &mut svc.state.subpage {
                if d.open_save.as_deref() == Some(&file) {
                    d.open_save = None;
                    d.shot = None;
                } else {
                    d.shot = shot.map(|u| (file.clone(), u));
                    d.open_save = Some(file);
                }
            }
        }
        return Ok(Some(json!({ "ok": true })));
    }
    if let Some(tid) = id.strip_prefix("saves.transfer_from.") {
        let from = (tid != "shared").then(|| tid.to_string());
        let from_id = svc.rt.block_on(api::saves(game_id)).ok().and_then(|v| {
            v["others"]
                .as_array()?
                .iter()
                .find(|o| o["id"].as_str().map(safe_id).as_deref().unwrap_or("shared") == tid)
                .map(|o| (o["id"].as_str().map(str::to_string), o["name"].as_str().unwrap_or(t.pick("Perfil", "Profile")).to_string()))
        });
        let (real_from, from_name) = from_id.unwrap_or((from, t.pick("Compartilhado", "Shared").into()));
        let list = svc
            .rt
            .block_on(api::other_saves(game_id, real_from.clone()))
            .map_err(|e| rpc_err(&e))?
            .as_array()
            .cloned()
            .unwrap_or_default();
        if let Some(Subpage::Saves(d)) = &mut svc.state.subpage {
            d.transfer = Some(TransferDraft {
                from: real_from,
                from_name,
                saves: list,
                chosen: BTreeSet::new(),
                keep: true,
            });
        }
        return Ok(Some(json!({ "ok": true })));
    }
    if id == "saves.transfer_cancel" {
        if let Some(Subpage::Saves(d)) = &mut svc.state.subpage {
            d.transfer = None;
        }
        return Ok(Some(json!({ "ok": true })));
    }
    if id == "saves.transfer_keep" {
        if let Some(Subpage::Saves(SavesDraft { transfer: Some(tr), .. })) = &mut svc.state.subpage {
            tr.keep = val == "true";
        }
        return Ok(Some(json!({ "ok": true })));
    }
    if let Some(sid) = id.strip_prefix("saves.transfer_pick.") {
        if let Some(Subpage::Saves(SavesDraft { transfer: Some(tr), .. })) = &mut svc.state.subpage {
            if let Some(file) = tr.saves.iter().find_map(|s| s["file"].as_str().filter(|f| safe_id(f) == sid).map(str::to_string)) {
                if val == "true" {
                    tr.chosen.insert(file);
                } else {
                    tr.chosen.remove(&file);
                }
            }
        }
        return Ok(Some(json!({ "ok": true })));
    }
    if id == "saves.transfer_confirm.primary" {
        let Some(Subpage::Saves(SavesDraft { transfer: Some(tr), .. })) = svc.state.subpage.clone() else {
            return Ok(Some(json!({ "ok": true })));
        };
        let files: Vec<String> = tr.chosen.into_iter().collect();
        svc.rt
            .block_on(api::transfer_saves(game_id, tr.from, files, tr.keep))
            .map_err(|e| rpc_err(&e))?;
        if let Some(Subpage::Saves(d)) = &mut svc.state.subpage {
            d.transfer = None;
        }
        return Ok(Some(json!({ "ok": true })));
    }
    if let Some(sid) = id.strip_prefix("saves.delete.") {
        if let Some(file) = resolve_save_file(svc, game_id, sid) {
            let confirmed = matches!(
                &svc.state.subpage,
                Some(Subpage::Saves(SavesDraft { confirming_delete: Some(c), .. })) if c == &file
            );
            if confirmed {
                svc.rt.block_on(api::delete_saves(game_id, vec![file])).map_err(|e| rpc_err(&e))?;
                if let Some(Subpage::Saves(d)) = &mut svc.state.subpage {
                    d.confirming_delete = None;
                    d.open_save = None;
                }
            } else if let Some(Subpage::Saves(d)) = &mut svc.state.subpage {
                d.confirming_delete = Some(file);
            }
        }
        return Ok(Some(json!({ "ok": true })));
    }
    Ok(None)
}

fn resolve_save_file(svc: &Service, game_id: &str, sid: &str) -> Option<String> {
    let v = svc.rt.block_on(api::saves(game_id)).ok()?;
    v["saves"]
        .as_array()?
        .iter()
        .find_map(|s| s["file"].as_str().filter(|f| safe_id(f) == sid).map(str::to_string))
}
