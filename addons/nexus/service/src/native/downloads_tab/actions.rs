//! Actions for an individual download in the live queue.
use super::super::{
    Service, Subpage, UiText,
    deployment_job, install_sequence,
    mods_tab::resolve_mod_id,
    rpc_err, safe_id,
};
use crate::commands::api;
use serde_json::{Value, json};

fn resolve_live_download_id(sid: &str) -> String {
    api::list_downloads()
        .ok()
        .and_then(|list| {
            list.into_iter()
                .find(|d| safe_id(&d.id) == sid || d.id == sid)
                .map(|d| d.id)
        })
        .unwrap_or_else(|| sid.to_string())
}

fn resolve_mod_from_download_or_segment(
    svc: &Service,
    game_id: &str,
    rest: &str,
) -> Option<String> {
    if let Some((sid, msid)) = rest.split_once('.') {
        if let Some(mid) = resolve_mod_id(svc, game_id, msid) {
            return Some(mid);
        }
        return lookup_entry_mod_id(svc, game_id, sid);
    }
    lookup_entry_mod_id(svc, game_id, rest)
}

fn lookup_entry_mod_id(svc: &Service, game_id: &str, sid: &str) -> Option<String> {
    let raw = api::list_downloads()
        .ok()?
        .into_iter()
        .find(|d| safe_id(&d.id) == sid || d.id == sid)
        .and_then(|d| d.mod_entry_id)?;
    resolve_mod_id(svc, game_id, &raw).or(Some(raw))
}

pub(in crate::native) fn handle_action(
    svc: &mut Service,
    game_id: &str,
    id: &str,
    val: &str,
    t: &UiText,
) -> Result<Option<Value>, peligames_addon_kit::protocol::RpcError> {
    if id == "dl.watch" {
        api::set_watch_enabled(val == "true");
        return Ok(Some(json!({ "ok": true })));
    }
    if let Some(rest) = id.strip_prefix("dl.start.") {
        if let Some((sid, _)) = rest.split_once('.') {
            let did = resolve_live_download_id(sid);
            api::start_download(&did, game_id).map_err(|e| rpc_err(&e))?;
        }
        return Ok(Some(json!({ "ok": true })));
    }
    if let Some(sid) = id.strip_prefix("dl.open_browser.").or_else(|| id.strip_prefix("dl.resume.")) {
        let did = resolve_live_download_id(sid);
        svc.rt
            .block_on(api::retry_download(&did))
            .map_err(|e| rpc_err(&e))?;
        return Ok(Some(json!({ "ok": true })));
    }
    if let Some(sid) = id.strip_prefix("dl.import_manual.") {
        let did = resolve_live_download_id(sid);
        let p = std::path::PathBuf::from(val);
        let job = deployment_job::run(svc, async move { api::import_download_file(&did, &p).await })?;
        return Ok(Some(json!({ "job": job })));
    }
    if let Some(sid) = id.strip_prefix("dl.cancel.") {
        let did = resolve_live_download_id(sid);
        api::cancel_download(&did).map_err(|e| rpc_err(&e))?;
        return Ok(Some(json!({ "ok": true })));
    }
    if let Some(sid) = id.strip_prefix("dl.reqs.") {
        let did = resolve_live_download_id(sid);
        if let Some(d) = api::list_downloads()
            .ok()
            .and_then(|list| list.into_iter().find(|item| item.id == did))
        {
            if let Some(reqs) = d.requirements {
                let req_val = serde_json::to_value(reqs).unwrap_or(Value::Null);
                svc.state.subpage = Some(Subpage::DownloadRequirements {
                    title: d.name,
                    domain: d.domain,
                    mod_id: d.mod_id,
                    requirements: req_val,
                });
            }
        }
        return Ok(Some(json!({ "ok": true })));
    }
    if let Some(rest) = id.strip_prefix("dl.view_mod.") {
        if let Some(mid) = resolve_mod_from_download_or_segment(svc, game_id, rest) {
            svc.state.subpage = Some(Subpage::ModInspector { mod_id: mid });
        }
        return Ok(Some(json!({ "ok": true })));
    }
    if let Some(rest) = id.strip_prefix("dl.install.") {
        if let Some(mid) = resolve_mod_from_download_or_segment(svc, game_id, rest) {
            return install_sequence::start(svc, game_id, &mid, t);
        }
        return Ok(Some(json!({ "ok": true })));
    }
    Ok(None)
}
