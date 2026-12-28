//! Nexus Mods account: the card of the Hub, the line in a game's management page and the gate of the online pages.
use super::{
    controls::{button, danger, row, switch},
    rpc_err, Service, UiText,
};
use crate::commands::api::{self, AccountState};
use peligames_addon_kit::native_ui::{Control, StatusTone};
use serde_json::{json, Value};

const PENDING: (&str, &str) = ("Autorize no navegador e volte aqui.", "Authorize in your browser and come back here.");
const NO_PASSWORD: (&str, &str) = (
    "O login é feito no site do Nexus. O PeliGames não vê sua senha.",
    "You sign in on the Nexus site. PeliGames never sees your password.",
);

/// Who is signed in, with the button that matters now.
pub(super) fn card(t: &UiText, account: &AccountState) -> Control {
    let (icon, tone, title, subtitle) = if let Some(user) = &account.account {
        ("connection-check", StatusTone::Success, user.name.clone(), tier(t, user.is_premium).to_owned())
    } else if account.pending {
        (
            "connection-chainLinked",
            StatusTone::Accent,
            t.pick(PENDING.0, PENDING.1).to_owned(),
            t.pick("A tela segue sozinha quando você terminar.", "This page continues on its own when you finish.").to_owned(),
        )
    } else if let Some(error) = &account.keyring_error {
        (
            "hub-info",
            StatusTone::Danger,
            t.pick("O sistema não conseguiu usar o login guardado", "Your system couldn't use the saved sign-in").to_owned(),
            error.clone(),
        )
    } else {
        (
            "connection-chainLinked",
            StatusTone::Muted,
            t.pick("Nenhuma conta conectada", "No account connected").to_owned(),
            t.pick(NO_PASSWORD.0, NO_PASSWORD.1).to_owned(),
        )
    };
    let mut actions = actions(t, account);
    if account.account.is_none() && !account.pending {
        actions.push(create_account(t));
    }
    Control::StatusCard {
        icon: icon.into(),
        tone,
        title,
        subtitle,
        // The one moment this choice matters outside the advanced page.
        body: account.keyring_error.iter().map(|_| temporary_switch(t, account)).collect(),
        actions,
    }
}

/// The account in a single line, for the page of one game.
pub(super) fn summary(t: &UiText, account: &AccountState) -> Control {
    let hint = if let Some(user) = &account.account {
        format!("{} · {}", user.name, tier(t, user.is_premium))
    } else if account.pending {
        t.pick(PENDING.0, PENDING.1).into()
    } else if let Some(error) = &account.keyring_error {
        error.clone()
    } else {
        t.pick(
            "Nenhuma conta conectada. Só o catálogo e as coleções precisam dela.",
            "No account connected. Only the catalog and collections need one.",
        )
        .into()
    };
    row(t.pick("Conta do Nexus", "Nexus account"), &hint, actions(t, account))
}

fn tier(t: &UiText, premium: bool) -> &'static str {
    if premium {
        t.pick("Premium: baixa direto por aqui", "Premium: downloads start right here")
    } else {
        t.pick("Conta gratuita: os downloads passam pelo site", "Free account: downloads go through the site")
    }
}

fn actions(t: &UiText, account: &AccountState) -> Vec<Control> {
    if account.account.is_some() {
        return vec![danger(
            "conn.disconnect",
            t.pick("Desconectar", "Disconnect"),
            true,
            t.pick("Tirar a conta do Nexus deste computador?", "Remove the Nexus account from this computer?"),
        )];
    }
    let check = button("conn.refresh", t.pick("Conferir de novo", "Check again"), true);
    if account.pending {
        return vec![check, button("conn.cancel", t.pick("Cancelar login", "Cancel sign-in"), true)];
    }
    let mut actions = vec![connect(t)];
    if account.keyring_error.is_some() {
        actions.push(check);
    }
    actions
}

fn connect(t: &UiText) -> Control {
    button("conn.login.primary", t.pick("Conectar conta", "Connect account"), true)
}

fn create_account(t: &UiText) -> Control {
    Control::Link {
        label: t.pick("Criar conta no Nexus Mods", "Create a Nexus Mods account").into(),
        url: "https://users.nexusmods.com/register".into(),
    }
}

pub(super) fn temporary_switch(t: &UiText, account: &AccountState) -> Control {
    let can_change = account.account.is_none() && !account.pending && !account.in_use;
    row(
        t.pick("Guardar o login só até fechar o PeliGames", "Keep me signed in only until PeliGames closes"),
        if can_change {
            t.pick(
                "Use se o sistema não conseguir guardar o login.",
                "Use this if your system can't store the sign-in.",
            )
        } else {
            t.pick("Desconecte a conta antes de mudar isto.", "Disconnect your account before changing this.")
        },
        vec![switch("conn.storage.temporary", account.temporary, can_change)],
    )
}

/// What the online pages show instead of their content until there is an account.
pub(crate) fn account_gate_callout(t: &UiText, account: &AccountState) -> Control {
    let (title, subtitle, actions) = if account.pending {
        (
            t.pick(PENDING.0, PENDING.1),
            t.pick("Esta página abre sozinha quando você terminar.", "This page opens on its own when you finish.").to_owned(),
            actions(t, account),
        )
    } else {
        let mut subtitle = t.pick(NO_PASSWORD.0, NO_PASSWORD.1).to_owned();
        if let Some(error) = &account.keyring_error {
            subtitle.push_str(&format!("\n\n{error}"));
        }
        (
            t.pick("Conecte sua conta do Nexus Mods", "Connect your Nexus Mods account"),
            subtitle,
            vec![connect(t), create_account(t)],
        )
    };
    Control::Callout {
        icon: "connection-chainLinked".into(),
        title: title.into(),
        subtitle,
        items: Vec::new(),
        actions,
    }
}

pub(super) fn handle_action(
    svc: &mut Service,
    id: &str,
    val: &str,
    lang: &str,
    t: &UiText,
) -> Result<Option<Value>, peligames_addon_kit::protocol::RpcError> {
    match id {
        "conn.login.primary" => {
            let url = svc
                .rt
                .block_on(api::start_oauth(lang))
                .map_err(|e| rpc_err(&e))?;
            svc.state.note = Some(t.pick(PENDING.0, PENDING.1).into());
            Ok(Some(json!({ "ok": true, "open_url": url })))
        }
        "conn.cancel" => {
            svc.rt.block_on(api::cancel_oauth());
            Ok(Some(json!({ "ok": true })))
        }
        "conn.disconnect" => {
            svc.rt
                .block_on(api::disconnect_oauth())
                .map_err(|e| rpc_err(&e))?;
            Ok(Some(json!({ "ok": true })))
        }
        "conn.refresh" => {
            let _ = svc.rt.block_on(api::refresh_account_state());
            Ok(Some(json!({ "ok": true })))
        }
        "conn.storage.temporary" => {
            api::set_temporary_storage(val == "true").map_err(|e| rpc_err(&e))?;
            Ok(Some(json!({ "ok": true })))
        }
        _ => Ok(None),
    }
}
