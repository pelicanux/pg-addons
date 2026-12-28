//! `nxm://` links: the site's download button opens in PeliGames.
use super::{
    controls::{self, button},
    rpc_err, Service, UiText,
};
use crate::commands::api;
use peligames_addon_kit::{native_ui::Control, protocol::RpcError};
use serde_json::{json, Value};

const REGISTER: &str = "system.register_nxm";

/// Says whether the links open here, with a button only when they do not.
pub(super) fn row(t: &UiText) -> Control {
    let ready = api::nxm_handler_registered();
    controls::row(
        t.pick("Links do site do Nexus", "Nexus site links"),
        if ready {
            t.pick(
                "Pronto: o botão \"Mod Manager Download\" do site abre aqui.",
                "Ready: the site's \"Mod Manager Download\" button opens here.",
            )
        } else {
            t.pick(
                "O botão \"Mod Manager Download\" do site ainda não abre no PeliGames.",
                "The site's \"Mod Manager Download\" button doesn't open in PeliGames yet.",
            )
        },
        if ready {
            Vec::new()
        } else {
            vec![button(REGISTER, t.pick("Ativar links do site", "Enable site links"), true)]
        },
    )
}

pub(super) fn handle_action(svc: &mut Service, id: &str, t: &UiText) -> Result<Option<Value>, RpcError> {
    if id != REGISTER {
        return Ok(None);
    }
    svc.rt.block_on(api::register_nxm_handler()).map_err(|e| rpc_err(&e))?;
    svc.state.note =
        Some(t.pick("Pronto: os links do site abrem no PeliGames.", "Ready: site links open in PeliGames.").into());
    Ok(Some(json!({ "ok": true })))
}
