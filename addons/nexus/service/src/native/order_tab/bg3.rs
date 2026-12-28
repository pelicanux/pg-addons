//! Load order of Baldur's Gate 3 (`modsettings.lsx`).
use crate::commands::api::{self, GameView};
use crate::native::{
    controls::{arrows, button, row, section, switch, text},
    rpc_err, safe_id, Service, UiText,
};
use peligames_addon_kit::{
    native_ui::{Control, Section},
    protocol::RpcError,
};
use serde_json::{json, Value};
use std::path::Path;

pub(super) fn sections(t: &UiText, game: &GameView, view: &Value) -> Vec<Section> {
    let idle = !game.running;
    let mut order = vec![row(
        t.pick("Gravar a ordem no jogo sozinho", "Write the order to the game automatically"),
        t.pick("Sempre que os mods mudarem.", "Whenever the mods change."),
        vec![
            switch("bg3.auto_export", view["auto_export"] == true, idle),
            button("bg3.export_game.primary", t.pick("Gravar agora", "Write now"), idle),
        ],
    )];
    if view["mod_fixer"] == true {
        order.push(row(
            "Mod Fixer",
            t.pick(
                "Alguns mods deste formato podem precisar dele.",
                "Some mods in this format may need it.",
            ),
            vec![Control::Link {
                label: t.pick("Ver página", "Open page").into(),
                url: "https://www.nexusmods.com/baldursgate3/mods/141?tab=description".into(),
            }],
        ));
    }

    let entries = view["entries"].as_array().map_or(&[][..], Vec::as_slice);
    let locked = |entry: &Value| entry["locked"] == true;
    let mut list: Vec<Control> = entries
        .iter()
        .enumerate()
        .map(|(index, entry)| {
            let file = entry["file"].as_str().unwrap_or("");
            let mut details = vec![file, entry["managed"].as_str().unwrap_or(t.pick("Externo", "External"))];
            if locked(entry) {
                details.push(t.pick("posição fixa", "fixed position"));
            }
            let up = index > 0 && !locked(&entries[index - 1]);
            Control::Item {
                badge: Some((index + 1).to_string()),
                leading: Vec::new(),
                title: entry["name"].as_str().unwrap_or(file).into(),
                subtitle: details.join(" · "),
                accent: None,
                actions: if locked(entry) {
                    Vec::new()
                } else {
                    arrows(t, "bg3", &safe_id(file), up, index + 1 < entries.len(), idle)
                },
                reorder: None,
            }
        })
        .collect();
    if list.is_empty() {
        list.push(text(t.pick("Nenhum mod na ordem de carga.", "No mods in the load order.")));
    }

    let picker = |id: &str, label: &str, extensions: &[&str], directory: bool| Control::FilePicker {
        id: id.into(),
        label: label.into(),
        hint: String::new(),
        extensions: extensions.iter().map(|extension| (*extension).to_owned()).collect(),
        directory,
        enabled: idle,
    };
    let files = vec![
        row(
            t.pick("Trazer uma ordem", "Bring in an order"),
            t.pick("Da que está no jogo ou de um arquivo .lsx ou .json.", "From the game or from a .lsx or .json file."),
            vec![
                button("bg3.import_game", t.pick("Do jogo", "From the game"), idle),
                picker("bg3.import_file", t.pick("De um arquivo", "From a file"), &["lsx", "json"], false),
            ],
        ),
        row(
            t.pick("Arquivo da ordem", "Order file"),
            "modsettings.lsx",
            vec![
                picker("bg3.export_dir", t.pick("Salvar uma cópia", "Save a copy"), &[], true),
                button("bg3.open_settings", t.pick("Abrir", "Open"), true),
            ],
        ),
    ];
    vec![
        section("", order),
        section("Mods", list),
        section(t.pick("Importar e exportar", "Import and export"), files),
    ]
}

pub(super) fn handle_action(
    svc: &mut Service,
    game_id: &str,
    id: &str,
    val: &str,
    t: &UiText,
) -> Result<Option<Value>, RpcError> {
    if id == "bg3.import_game" || id == "bg3.import_file" {
        let src = if id == "bg3.import_game" { "" } else { val };
        svc.rt
            .block_on(api::import_load_order(game_id, src))
            .map_err(|e| rpc_err(&e))?;
        svc.state.note = Some(t.pick("Ordem importada.", "Load order imported.").into());
        return Ok(Some(json!({ "ok": true })));
    }
    if id == "bg3.export_game.primary" || id == "bg3.export_dir" {
        let target = if id == "bg3.export_game.primary" {
            String::new()
        } else {
            Path::new(val)
                .join("modsettings.lsx")
                .to_string_lossy()
                .into_owned()
        };
        svc.rt
            .block_on(api::export_load_order(game_id, &target))
            .map_err(|e| rpc_err(&e))?;
        svc.state.note = Some(t.pick("Ordem exportada.", "Load order exported.").into());
        return Ok(Some(json!({ "ok": true })));
    }
    if id == "bg3.auto_export" {
        svc.rt
            .block_on(api::set_load_order_auto_export(game_id, val == "true"))
            .map_err(|e| rpc_err(&e))?;
        return Ok(Some(json!({ "ok": true })));
    }
    if id == "bg3.open_settings" {
        if let Ok(v) = svc.rt.block_on(api::load_order(game_id)) {
            if let Some(p) = v["settings"].as_str() {
                api::open_file(Path::new(p)).map_err(|e| rpc_err(&e))?;
            }
        }
        return Ok(Some(json!({ "ok": true })));
    }
    if let Some(sid) = id
        .strip_prefix("bg3.up.")
        .or_else(|| id.strip_prefix("bg3.down."))
    {
        let up = id.starts_with("bg3.up.");
        if let Ok(v) = svc.rt.block_on(api::load_order(game_id)) {
            if let Some(entries) = v["entries"].as_array() {
                let mut order: Vec<String> = entries
                    .iter()
                    .filter_map(|e| e["file"].as_str().map(str::to_string))
                    .collect();
                if let Some(idx) = order.iter().position(|f| safe_id(f) == sid) {
                    let tgt = if up {
                        idx.saturating_sub(1)
                    } else {
                        (idx + 1).min(order.len() - 1)
                    };
                    if !entries[tgt]["locked"].as_bool().unwrap_or(false) {
                        order.swap(idx, tgt);
                        svc.rt
                            .block_on(api::set_load_order(game_id, order))
                            .map_err(|e| rpc_err(&e))?;
                    }
                }
            }
        }
        return Ok(Some(json!({ "ok": true })));
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_is_on_the_page_and_fixed_entries_have_no_arrows() {
        let game: GameView = serde_json::from_value(json!({
            "id": "bg3", "name": "Baldur's Gate 3", "directory": "/fixture/game", "platform": "proton",
            "compat_data": "/fixture/prefix", "proton": "", "nexus_domain": "baldursgate3", "adapter": "deployment",
            "running": false, "deploy_method": "copy", "load_order_kind": "baldurs_gate3", "saves_supported": false,
            "game_tools": [], "mods": [], "detected_mods": [], "frameworks": [],
        }))
        .unwrap();
        let view = json!({ "auto_export": true, "entries": [
            { "file": "Gustav.pak", "name": "Gustav", "locked": true },
            { "file": "A.pak", "name": "A", "managed": "Mod A" },
            { "file": "B.pak", "name": "B", "managed": "Mod B" },
        ]});
        let page = serde_json::to_string(&sections(&UiText::from_lang("pt-BR"), &game, &view)).unwrap();
        for expected in ["posição fixa", "bg3.down.A.pak", "bg3.up.B.pak", "bg3.import_game", "bg3.export_dir"] {
            assert!(page.contains(expected), "{expected}");
        }
        for absent in ["Gustav.pak\",\"icon", "bg3.up.A.pak", "bg3.down.B.pak", "bg3.down.Gustav.pak"] {
            assert!(!page.contains(absent), "{absent}");
        }
    }
}
