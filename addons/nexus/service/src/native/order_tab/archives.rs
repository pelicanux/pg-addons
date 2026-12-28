//! BA2 list of Fallout 76, in the order written to the Custom INI.
use crate::commands::api;
use crate::native::{
    controls::{arrows, button, row, section, text},
    rpc_err, safe_id, Service, UiText,
};
use peligames_addon_kit::{
    native_ui::{Control, Section},
    protocol::RpcError,
};
use serde_json::{json, Value};
use std::path::Path;

pub(super) fn section_of(t: &UiText, order: &Value, running: bool) -> Section {
    let entries = order["entries"].as_array().map_or(&[][..], Vec::as_slice);
    let mut controls = vec![row(
        t.pick("Arquivos BA2 dos mods", "BA2 archives of the mods"),
        t.pick(
            "O jogo lê de cima para baixo: quem está mais abaixo vale mais. A ordem fica guardada no perfil e arquivos de mods novos entram no início.",
            "The game reads from top to bottom: the ones further down win. The order is saved in the profile and archives of new mods go to the start.",
        ),
        vec![button(
            "order.archive.open",
            t.pick("Abrir arquivo de ordem", "Open load order file"),
            order["ini"].as_str().is_some_and(|path| Path::new(path).is_file()),
        )],
    )];
    if entries.is_empty() {
        controls.push(text(t.pick(
            "Nenhum arquivo BA2 na lista. Instale e ative mods com arquivos .ba2.",
            "No BA2 archive in the list. Install and enable mods with .ba2 files.",
        )));
    }
    for (index, entry) in entries.iter().enumerate() {
        let name = entry["name"].as_str().unwrap_or("");
        let owner = entry["managed"].as_str().unwrap_or(t.pick("Manual / desconhecido", "Manual / unknown"));
        // The position keeps names that differ only in symbols from sharing an id.
        let key = format!("{index}.{}", safe_id(name));
        controls.push(Control::Item {
            badge: Some((index + 1).to_string()),
            leading: Vec::new(),
            title: name.into(),
            subtitle: owner.into(),
            accent: None,
            actions: arrows(t, "order.archive", &key, index > 0, index + 1 < entries.len(), !running),
            reorder: None,
        });
    }
    section("", controls)
}

/// The complete list with one archive moved, or nothing when the row no longer
/// matches the list on disk or is already at its limit.
fn moved_archive(order: &Value, key: &str, up: bool) -> Option<Vec<String>> {
    let mut names: Vec<String> = order["entries"]
        .as_array()?
        .iter()
        .filter_map(|entry| entry["name"].as_str().map(str::to_owned))
        .collect();
    let (index, sid) = key.split_once('.')?;
    let index: usize = index.parse().ok()?;
    names.get(index).filter(|name| safe_id(name) == sid)?;
    let other = if up { index.checked_sub(1)? } else { index + 1 };
    if other >= names.len() {
        return None;
    }
    names.swap(index, other);
    Some(names)
}

pub(super) fn handle_action(svc: &mut Service, game_id: &str, id: &str) -> Result<Option<Value>, RpcError> {
    if id == "order.archive.open" {
        let order = svc.rt.block_on(api::archive_order(game_id)).map_err(|e| rpc_err(&e))?;
        let ini = order["ini"].as_str().ok_or_else(|| rpc_err("Arquivo de ordem indisponível."))?;
        api::open_file(Path::new(ini)).map_err(|e| rpc_err(&e))?;
        return Ok(Some(json!({ "ok": true })));
    }
    let (key, up) = match (id.strip_prefix("order.archive.up."), id.strip_prefix("order.archive.down.")) {
        (Some(key), _) => (key, true),
        (_, Some(key)) => (key, false),
        _ => return Ok(None),
    };
    let order = svc.rt.block_on(api::archive_order(game_id)).map_err(|e| rpc_err(&e))?;
    if let Some(names) = moved_archive(&order, key, up) {
        svc.rt.block_on(api::set_archive_order(game_id, names)).map_err(|e| rpc_err(&e))?;
    }
    Ok(Some(json!({ "ok": true })))
}

#[cfg(test)]
mod tests {
    use super::*;
    use peligames_addon_kit::native_ui::{self as ui, View};

    #[test]
    fn archive_order_shows_owners_and_moves_neighbours() {
        let t = UiText::from_lang("pt-BR");
        let shown = |order: &Value, running: bool| {
            let view = View {
                title: "Nexus Mods".into(),
                notice: None,
                refresh_ms: None,
                select_category: None,
                subpage: None,
                categories: vec![crate::native::controls::category("order", "Order", "list", "", vec![section_of(&t, order, running)])],
            };
            ui::validate(&view).unwrap();
            serde_json::to_value(&view.categories[0].sections[0].controls).unwrap()
        };
        // More rows than the old cut, and two names that share the same safe id.
        let mut entries = vec![
            json!({"name": "My Mod.ba2", "managed": "Better Inventory"}),
            json!({"name": "My_Mod.ba2", "managed": null}),
        ];
        entries.extend((0..60).map(|n| json!({"name": format!("Extra{n}.ba2"), "managed": null})));
        let order = json!({"entries": entries, "ini": "/fixture/missing/Fallout76Custom.ini"});
        let page = shown(&order, false);
        let rows: Vec<&Value> = page.as_array().unwrap().iter().filter(|c| c["kind"] == "item").collect();
        assert_eq!(rows.len(), 62);
        assert_eq!((&rows[0]["title"], &rows[0]["subtitle"]), (&json!("My Mod.ba2"), &json!("Better Inventory")));
        assert_eq!((&rows[1]["badge"], &rows[1]["subtitle"]), (&json!("2"), &json!("Manual / desconhecido")));
        let buttons = |row: &Value| -> Vec<String> {
            row["actions"].as_array().unwrap().iter().map(|b| b["id"].as_str().unwrap().to_owned()).collect()
        };
        assert_eq!(buttons(rows[0]), ["order.archive.down.0.My_Mod.ba2"]);
        assert_eq!(buttons(rows[1]), ["order.archive.up.1.My_Mod.ba2", "order.archive.down.1.My_Mod.ba2"]);
        assert_eq!(buttons(rows[61]), ["order.archive.up.61.Extra59.ba2"]);

        let moved = moved_archive(&order, "1.My_Mod.ba2", true).unwrap();
        assert_eq!(moved[..3], ["My_Mod.ba2", "My Mod.ba2", "Extra0.ba2"]);
        assert_eq!(moved.len(), 62);
        assert!(moved_archive(&order, "0.My_Mod.ba2", true).is_none());
        assert!(moved_archive(&order, "61.Extra59.ba2", false).is_none());
        assert!(moved_archive(&order, "1.Extra0.ba2", true).is_none(), "stale row");

        let empty = shown(&json!({"entries": [], "ini": "/fixture/x.ini"}), false);
        assert!(empty.to_string().contains("Nenhum arquivo BA2 na lista"));
        let locked = shown(&order, true);
        assert!(!locked.to_string().contains("\"enabled\":true"));
    }
}
