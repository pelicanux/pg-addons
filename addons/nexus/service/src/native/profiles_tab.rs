//! `Perfis e saves` category: the profile in use and the way to its pages.
use super::{
    controls::{self, button, row, section, text},
    rpc_err, Service, UiText,
};
use crate::commands::api::{self, GameView};
use peligames_addon_kit::{
    native_ui::{Category, Choice, Control},
    protocol::RpcError,
};
use serde_json::{json, Value};

pub(super) fn category(t: &UiText, game: &GameView, profiles: Option<&Value>) -> Category {
    let list = profiles.and_then(Value::as_array).map_or(&[][..], Vec::as_slice);
    let active = list.iter().find(|profile| profile["active"] == true);
    let mut controls = Vec::new();
    if list.is_empty() {
        controls.push(text(t.pick(
            "Os perfis aparecem aqui depois do primeiro mod.",
            "Profiles show up here after the first mod.",
        )));
    } else {
        controls.push(row(
            t.pick("Perfil em uso", "Profile in use"),
            t.pick(
                "Cada perfil guarda quais mods estão ligados e a ordem deles.",
                "Each profile remembers which mods are on and their order.",
            ),
            vec![
                Control::Select {
                    id: "profiles.switch".into(),
                    label: String::new(),
                    value: active.and_then(|profile| profile["id"].as_str()).unwrap_or_default().into(),
                    choices: list
                        .iter()
                        .map(|profile| Choice {
                            value: profile["id"].as_str().unwrap_or_default().into(),
                            label: profile["name"].as_str().unwrap_or(t.pick("Perfil", "Profile")).into(),
                        })
                        .collect(),
                    enabled: !game.running,
                },
                button("profiles.open", t.pick("Gerenciar perfis", "Manage profiles"), !game.running),
            ],
        ));
    }
    if game.saves_supported {
        controls.push(row(
            "Saves",
            t.pick(
                "Veja seus saves, confira se falta algum plugin e traga saves de outro perfil.",
                "See your saves, check for missing plugins and bring saves from another profile.",
            ),
            vec![button("saves.open", t.pick("Ver saves", "View saves"), true)],
        ));
    }
    let label = if game.saves_supported { t.pick("Perfis e saves", "Profiles & saves") } else { t.pick("Perfis", "Profiles") };
    controls::category("profiles", label, "folder", "", vec![section("", controls)])
}

pub(super) fn handle_action(svc: &mut Service, game_id: &str, id: &str, val: &str) -> Result<Option<Value>, RpcError> {
    if id != "profiles.switch" {
        return Ok(None);
    }
    svc.rt.block_on(api::switch_user_profile(game_id, val)).map_err(|e| rpc_err(&e))?;
    Ok(Some(json!({ "ok": true })))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saves_only_show_up_in_games_that_have_them() {
        let page = |saves: bool| {
            let game: GameView = serde_json::from_value(json!({
                "id": "g", "name": "Game", "directory": "/fixture/game", "platform": "proton", "compat_data": "",
                "proton": "", "nexus_domain": "", "adapter": "deployment", "running": true, "deploy_method": "copy",
                "load_order_kind": "", "saves_supported": saves, "game_tools": [], "mods": [], "detected_mods": [],
                "frameworks": [],
            }))
            .unwrap();
            let profiles = json!([{ "id": "default", "name": "Padrão", "active": true }]);
            serde_json::to_string(&category(&UiText::from_lang("pt-BR"), &game, Some(&profiles))).unwrap()
        };
        assert!(page(true).contains("saves.open") && page(true).contains("Perfis e saves"));
        assert!(!page(false).contains("saves.open") && !page(false).contains("Perfis e saves"));
        assert!(page(false).contains("profiles.open") && !page(false).contains("profiles.create"));
    }
}
