//! Actions of the mod list: import, order, batch changes and starting the game with them.
use super::{
    super::{deployment_job, install_sequence, rpc_err, safe_id, state::Subpage, Service, UiText},
    LAUNCH, STOP,
};
use crate::commands::api;
use serde_json::{json, Value};
use std::path::Path;

pub(in crate::native) fn handle_action(
    svc: &mut Service,
    game_id: &str,
    id: &str,
    val: &str,
    t: &UiText,
) -> Result<Option<Value>, peligames_addon_kit::protocol::RpcError> {
    if matches!(id, "mods.tile.catalog" | "mods.tile.catalog.empty") {
        svc.state.subpage = Some(Subpage::Catalog);
        return Ok(Some(json!({ "ok": true })));
    }
    if id == "mods.tile.folder" {
        if let Some(g) = svc.rt.block_on(api::get_game(game_id)).map_err(|e| rpc_err(&e))? {
            let folder = g
                .mods_dir
                .or_else(|| g.mods.first().and_then(|m| Path::new(&m.archive).parent().map(|p| p.to_string_lossy().into_owned())));
            if let Some(f) = folder {
                api::open_folder(Path::new(&f)).map_err(|e| rpc_err(&e))?;
            }
        }
        return Ok(Some(json!({ "ok": true })));
    }
    if id == LAUNCH {
        let game_id = game_id.to_owned();
        return deployment_job::start(svc, false, async move { api::launch_game(&game_id).await });
    }
    if id == STOP {
        svc.rt.block_on(api::stop_game(game_id)).map_err(|e| rpc_err(&e))?;
        return Ok(Some(json!({ "ok": true })));
    }
    if id == "mods.filter" {
        svc.state.mod_filter = val.to_string();
        return Ok(Some(json!({ "ok": true })));
    }
    if id == "mods.search.toggle" {
        svc.state.mod_search_open = !svc.state.mod_search_open;
        if !svc.state.mod_search_open {
            svc.state.mod_filter.clear();
        }
        return Ok(Some(json!({ "ok": true })));
    }
    if id == "mods.import" {
        return install_sequence::bring_and_start(svc, game_id, t, {
            let (game_id, file) = (game_id.to_owned(), val.to_owned());
            async move { api::import_archive(&game_id, &file).await }
        });
    }
    if id == "mods.batch.toggle" {
        svc.state.selecting_mods = !svc.state.selecting_mods;
        svc.state.selected_mods.clear();
        return Ok(Some(json!({ "ok": true })));
    }
    if id == "mods.batch.all" {
        if let Some(g) = svc.rt.block_on(api::get_game(game_id)).map_err(|e| rpc_err(&e))? {
            let q = svc.state.mod_filter.trim().to_ascii_lowercase();
            svc.state.selected_mods = g
                .mods
                .into_iter()
                .filter(|m| q.is_empty() || m.name.to_ascii_lowercase().contains(&q))
                .map(|m| m.id)
                .collect();
        }
        return Ok(Some(json!({ "ok": true })));
    }
    if matches!(id, "mods.batch.enable" | "mods.batch.disable" | "mods.batch.remove") {
        let targets: Vec<String> = svc.state.selected_mods.iter().cloned().collect();
        let (game_id, remove, enable) = (game_id.to_owned(), id == "mods.batch.remove", id == "mods.batch.enable");
        let started = deployment_job::start(svc, false, async move {
            for mid in targets {
                if remove {
                    api::remove_mod(&game_id, &mid).await?;
                } else {
                    api::set_mod_enabled(&game_id, &mid, enable).await?;
                }
            }
            Ok(())
        })?;
        svc.state.selected_mods.clear();
        svc.state.selecting_mods = false;
        return Ok(started);
    }
    if let Some(sid) = id.strip_prefix("mods.pick.") {
        if let Some(g) = svc.rt.block_on(api::get_game(game_id)).map_err(|e| rpc_err(&e))? {
            if let Some(m) = g.mods.into_iter().find(|m| safe_id(&m.id) == sid) {
                if val == "true" {
                    svc.state.selected_mods.insert(m.id);
                } else {
                    svc.state.selected_mods.remove(&m.id);
                }
            }
        }
        return Ok(Some(json!({ "ok": true })));
    }
    if let Some(sid) = id.strip_prefix("mods.info.") {
        if let Some(g) = svc.rt.block_on(api::get_game(game_id)).map_err(|e| rpc_err(&e))? {
            if let Some(m) = g.mods.into_iter().find(|m| safe_id(&m.id) == sid) {
                svc.state.subpage = Some(Subpage::ModInspector { mod_id: m.id });
            }
        }
        return Ok(Some(json!({ "ok": true })));
    }
    if let Some(sid) = id.strip_prefix("mods.toggle.") {
        if let Some(mid) = resolve_mod_id(svc, game_id, sid) {
            let game_id = game_id.to_owned();
            let enabled = val == "true";
            return deployment_job::start(svc, false, async move {
                api::set_mod_enabled(&game_id, &mid, enabled).await
            });
        }
        return Ok(Some(json!({ "ok": true })));
    }
    if let Some(sid) = id.strip_prefix("mods.enable_req.") {
        if let Some(mid) = resolve_mod_id(svc, game_id, sid) {
            let game_id = game_id.to_owned();
            return deployment_job::start(svc, false, async move { api::set_mod_enabled(&game_id, &mid, true).await });
        }
        return Ok(Some(json!({ "ok": true })));
    }
    if id == "mods.reorder" {
        let Some(game) = svc.rt.block_on(api::get_game(game_id)).map_err(|e| rpc_err(&e))? else {
            return Ok(Some(json!({ "ok": true })));
        };
        let order: Vec<String> = game.mods.iter().map(|m| safe_id(&m.id)).collect();
        let Some((from, to)) = reorder_move(&order, val).filter(|(from, to)| from != to) else {
            return Ok(Some(json!({ "ok": true })));
        };
        let (game_id, mod_id) = (game_id.to_owned(), game.mods[from].id.clone());
        let label = t.pick("Salvando ordem dos mods…", "Saving mod order…");
        return deployment_job::start_labelled(svc, label, async move {
            // One position at a time: the first refusal keeps the steps already made.
            for _ in 0..from.abs_diff(to) {
                api::move_mod(&game_id, &mod_id, to < from).await?;
            }
            Ok(())
        });
    }
    if let Some(sid) = id.strip_prefix("mods.remove.") {
        if let Some(mid) = resolve_mod_id(svc, game_id, sid) {
            if matches!(&svc.state.subpage, Some(Subpage::ModInspector { mod_id }) if mod_id == &mid) {
                svc.state.subpage = None;
            }
            let game_id = game_id.to_owned();
            return deployment_job::start(svc, false, async move { api::remove_mod(&game_id, &mid).await });
        }
        return Ok(Some(json!({ "ok": true })));
    }
    Ok(None)
}

/// Current and final positions asked for by a row drop (`source:target:before|after`)
/// or by the keyboard (`source:up|down`), always over the complete list.
fn reorder_move(order: &[String], value: &str) -> Option<(usize, usize)> {
    let position = |id: &str| order.iter().position(|item| item == id);
    let mut parts = value.split(':');
    let from = position(parts.next()?)?;
    let to = match (parts.next()?, parts.next(), parts.next()) {
        ("up", None, None) => from.saturating_sub(1),
        ("down", None, None) => from + 1,
        (target, Some(side @ ("before" | "after")), None) => {
            let slot = position(target)? + usize::from(side == "after");
            slot - usize::from(from < slot)
        }
        _ => return None,
    };
    Some((from, to.min(order.len() - 1)))
}

pub(in crate::native) fn resolve_mod_id(svc: &Service, game_id: &str, sid: &str) -> Option<String> {
    let g = svc.rt.block_on(api::get_game(game_id)).ok().flatten()?;
    g.mods
        .into_iter()
        .find(|m| safe_id(&m.id) == sid || m.id == sid)
        .map(|m| m.id)
}

#[cfg(test)]
mod tests {
    use super::reorder_move;

    #[test]
    fn row_moves_match_the_drop_side_and_stay_inside_the_list() {
        let order: Vec<String> = ["a", "b", "c", "d"].map(String::from).into();
        for (value, expected) in [
            ("a:c:before", Some((0, 1))),
            ("a:c:after", Some((0, 2))),
            ("d:b:before", Some((3, 1))),
            ("d:b:after", Some((3, 2))),
            ("a:d:after", Some((0, 3))),
            ("d:a:before", Some((3, 0))),
            // Dropping beside itself or beside the neighbour already there changes nothing.
            ("b:b:before", Some((1, 1))),
            ("b:b:after", Some((1, 1))),
            ("b:c:before", Some((1, 1))),
            ("b:a:after", Some((1, 1))),
            ("a:up", Some((0, 0))),
            ("b:up", Some((1, 0))),
            ("c:down", Some((2, 3))),
            ("d:down", Some((3, 3))),
            ("x:down", None),
            ("a:x:after", None),
            ("a:b", None),
            ("a:b:middle", None),
            ("a:b:after:c", None),
        ] {
            assert_eq!(reorder_move(&order, value), expected, "{value}");
        }
    }
}
