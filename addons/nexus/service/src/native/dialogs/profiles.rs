//! Profiles management dialog ("Perfis de mods": create, copy, rename, switch, delete, own_saves/own_settings).
use crate::commands::api::{self, GameView};
use crate::native::{Service, UiState, UiText, rpc_err, safe_id, state::Subpage};
use peligames_addon_kit::native_ui::{Choice, Control, Section, Subpage as UiSubpage, SwitchStyle};
use serde_json::{Value, json};

pub(crate) fn subpage(
    t: &UiText,
    state: &UiState,
    game: &GameView,
    profiles: Option<&Value>,
    editing_id: Option<&str>,
    editing_name: &str,
    removing_id: Option<&str>,
) -> UiSubpage {
    let mut list_controls = vec![Control::Text {
        label: String::new(),
        text: t.pick(
            "Cada perfil guarda quais mods estão ligados, a ordem deles e as escolhas do jogo. Ao trocar, os mods do perfil entram no lugar dos atuais.",
            "Each profile remembers which mods are on, their order and the game choices. Switching puts its mods in place of the current ones.",
        )
        .into(),
    }];

    let arr = profiles.and_then(Value::as_array).cloned().unwrap_or_default();
    for p in arr {
        let pid = p["id"].as_str().unwrap_or("");
        let pname = p["name"].as_str().unwrap_or(t.pick("Perfil", "Profile"));
        let active = p["active"].as_bool().unwrap_or(false);
        let enabled_cnt = p["enabled"].as_u64().unwrap_or(0);
        let saves_supported = p["saves_supported"].as_bool().unwrap_or(false);
        let own_saves = p["own_saves"].as_bool().unwrap_or(false);
        let own_settings = p["own_settings"].as_bool().unwrap_or(false);
        let sid = safe_id(pid);

        if editing_id == Some(pid) {
            list_controls.push(Control::Input {
                id: format!("profiles.rename_submit.{sid}"),
                label: format!("{}: {pname}", t.pick("Renomear perfil", "Rename profile")),
                placeholder: pname.to_string(),
                value: editing_name.to_string(),
                submit_label: t.pick("Salvar", "Save").into(),
                enabled: !game.running,
            });
        }

        let mut btns = Vec::new();
        if !active {
            btns.push(Control::Button {
                id: format!("profiles.switch_to.{sid}.primary"),
                label: t.pick("Usar", "Use").into(),
                enabled: !game.running,
                danger: false,
                confirmation: None,
            });
        }
        btns.push(Control::Button {
            id: format!("profiles.rename_start.{sid}"),
            label: t.pick("Renomear", "Rename").into(),
            enabled: !game.running,
            danger: false,
            confirmation: None,
        });
        if !active {
            btns.push(Control::Button {
                id: format!("profiles.delete_btn.{sid}"),
                label: if removing_id == Some(pid) {
                    t.pick("Confirmar exclusão", "Confirm delete").into()
                } else {
                    t.pick("Remover", "Remove").into()
                },
                enabled: !game.running,
                danger: true,
                confirmation: None,
            });
        }

        let status_line = format!(
            "{} · {}: {enabled_cnt}{}",
            if active {
                t.pick("Em uso", "In use")
            } else {
                t.pick("Guardado", "Saved")
            },
            t.pick("Mods ligados", "Mods on"),
            if removing_id == Some(pid) {
                format!(" · {}", t.pick("Clique novamente para excluir", "Click again to confirm"))
            } else {
                String::new()
            }
        );

        list_controls.push(Control::Row {
            label: pname.to_string(),
            text: status_line,
            controls: btns,
        });

        if saves_supported {
            list_controls.push(Control::Inline {
                controls: vec![
                    Control::Switch {
                        appearance: SwitchStyle::Rail,
                        id: format!("profiles.own_saves.{sid}"),
                        label: t.pick("Saves próprios", "Own saves").into(),
                        hint: String::new(),
                        enabled: !game.running,
                        checked: own_saves,
                        on: "true".into(),
                        off: "false".into(),
                    },
                    Control::Switch {
                        appearance: SwitchStyle::Rail,
                        id: format!("profiles.own_settings.{sid}"),
                        label: t.pick("Configurações próprias", "Own settings").into(),
                        hint: String::new(),
                        enabled: !game.running,
                        checked: own_settings,
                        on: "true".into(),
                        off: "false".into(),
                    },
                ],
            });
        }
    }

    let create_section = Section {
        title: t.pick("Criar novo perfil", "Create profile").into(),
        columns: false,
        controls: vec![
            Control::Input {
                id: "profiles.create_submit".into(),
                label: t.pick("Nome do perfil", "Profile name").into(),
                placeholder: t.pick("Nome do perfil", "Profile name").into(),
                value: String::new(),
                submit_label: t.pick("Criar perfil", "Create profile").into(),
                enabled: !game.running,
            },
            Control::Switch {
                appearance: SwitchStyle::Rail,
                id: "profiles.copy_toggle".into(),
                label: t.pick("Copiar o perfil em uso", "Copy the profile in use").into(),
                hint: t.pick(
                    "O perfil novo começa com os mods ligados e a ordem de agora.",
                    "The new profile starts with the current mods and order.",
                )
                .into(),
                enabled: !game.running,
                checked: state.profile_copy_current,
                on: "true".into(),
                off: "false".into(),
            },
        ],
    };

    UiSubpage {
        title: t.pick("Perfis de mods", "Mod profiles").into(),
        subtitle: game.name.clone(),
        breadcrumbs: vec![
            Choice { value: "dialog.close".into(), label: game.name.clone() },
            Choice { value: String::new(), label: t.pick("Perfis de mods", "Mod profiles").into() },
        ],
        back_id: "dialog.close".into(),
        back_label: t.pick("Fechar", "Close").into(),
        fullscreen: false,
        sections: vec![
            Section { title: String::new(), columns: false, controls: list_controls },
            create_section,
        ],
    }
}

pub(crate) fn handle_action(
    svc: &mut Service,
    game_id: &str,
    id: &str,
    val: &str,
    t: &UiText,
) -> Result<Option<Value>, peligames_addon_kit::protocol::RpcError> {
    if id == "profiles.open" {
        svc.state.subpage = Some(Subpage::Profiles {
            editing_id: None,
            editing_name: String::new(),
            removing_id: None,
        });
        return Ok(Some(json!({ "ok": true })));
    }
    if id == "profiles.copy_toggle" {
        svc.state.profile_copy_current = val == "true";
        return Ok(Some(json!({ "ok": true })));
    }
    if id == "profiles.create_submit" {
        let name = val.trim();
        if name.is_empty() {
            return Err(rpc_err(t.pick("Informe o nome do perfil.", "Enter profile name.")));
        }
        svc.rt
            .block_on(api::create_user_profile(game_id, name, svc.state.profile_copy_current))
            .map_err(|e| rpc_err(&e))?;
        svc.state.note = Some(t.pick("Perfil criado.", "Profile created.").into());
        return Ok(Some(json!({ "ok": true })));
    }
    if let Some(pid) = id.strip_prefix("profiles.switch_to.").and_then(|s| s.strip_suffix(".primary")) {
        svc.rt
            .block_on(api::switch_user_profile(game_id, pid))
            .map_err(|e| rpc_err(&e))?;
        svc.state.note = Some(t.pick("Perfil em uso.", "Profile in use.").into());
        return Ok(Some(json!({ "ok": true })));
    }
    if let Some(pid) = id.strip_prefix("profiles.rename_start.") {
        let current = svc
            .rt
            .block_on(api::user_profiles(game_id))
            .ok()
            .and_then(|v| v.as_array().cloned())
            .and_then(|arr| {
                arr.into_iter()
                    .find(|p| p["id"].as_str() == Some(pid))
                    .and_then(|p| p["name"].as_str().map(str::to_string))
            })
            .unwrap_or_default();
        svc.state.subpage = Some(Subpage::Profiles {
            editing_id: Some(pid.to_string()),
            editing_name: current,
            removing_id: None,
        });
        return Ok(Some(json!({ "ok": true })));
    }
    if let Some(pid) = id.strip_prefix("profiles.rename_submit.") {
        svc.rt
            .block_on(api::rename_user_profile(game_id, pid, val.trim()))
            .map_err(|e| rpc_err(&e))?;
        svc.state.subpage = Some(Subpage::Profiles {
            editing_id: None,
            editing_name: String::new(),
            removing_id: None,
        });
        return Ok(Some(json!({ "ok": true })));
    }
    if let Some(pid) = id.strip_prefix("profiles.delete_btn.") {
        let confirmed = matches!(
            &svc.state.subpage,
            Some(Subpage::Profiles { removing_id: Some(cur), .. }) if cur == pid
        );
        if confirmed {
            svc.rt
                .block_on(api::delete_user_profile(game_id, pid))
                .map_err(|e| rpc_err(&e))?;
            if let Some(Subpage::Profiles { removing_id, .. }) = &mut svc.state.subpage {
                *removing_id = None;
            }
        } else if let Some(Subpage::Profiles { removing_id, .. }) = &mut svc.state.subpage {
            *removing_id = Some(pid.to_string());
        }
        return Ok(Some(json!({ "ok": true })));
    }
    if let Some(pid) = id.strip_prefix("profiles.own_saves.") {
        let own_settings = profile_flag(svc, game_id, pid, "own_settings");
        svc.rt
            .block_on(api::set_profile_options(game_id, pid, val == "true", own_settings))
            .map_err(|e| rpc_err(&e))?;
        return Ok(Some(json!({ "ok": true })));
    }
    if let Some(pid) = id.strip_prefix("profiles.own_settings.") {
        let own_saves = profile_flag(svc, game_id, pid, "own_saves");
        svc.rt
            .block_on(api::set_profile_options(game_id, pid, own_saves, val == "true"))
            .map_err(|e| rpc_err(&e))?;
        return Ok(Some(json!({ "ok": true })));
    }
    Ok(None)
}

fn profile_flag(svc: &Service, game_id: &str, pid: &str, field: &str) -> bool {
    svc.rt
        .block_on(api::user_profiles(game_id))
        .ok()
        .and_then(|v| v.as_array().cloned())
        .and_then(|arr| arr.into_iter().find(|p| p["id"].as_str() == Some(pid)))
        .and_then(|p| p[field].as_bool())
        .unwrap_or(false)
}
