//! Hub page of the add-on (`Target::Settings`): what applies to every game.
use super::{
    backup, connection,
    controls::{category, danger, row, section, text},
    site_links, Service, UiText,
};
use crate::commands::api::{self, AccountState};
use crate::compat::paths;
use peligames_addon_kit::{
    native_ui::{Category, Context, Control},
    protocol::RpcError,
};
use serde_json::{json, Value};

const RESET_COPIES: &str = "hub.restore-backup-preference";

pub(super) fn categories(
    t: &UiText,
    account: &AccountState,
    backup_settings: &Value,
    backup_list: &Value,
) -> Vec<Category> {
    vec![
        category(
            "account",
            t.pick("Conta", "Account"),
            "connection-chainLinked",
            t.pick(
                "Necessária só para o catálogo e as coleções. Mods locais funcionam sem conta.",
                "Only needed for the catalog and collections. Local mods work without an account.",
            ),
            vec![
                section("", vec![connection::card(t, account)]),
                section(
                    "",
                    vec![text(t.pick(
                        "Depois de conectar, abra um jogo e entre em Mods.",
                        "Once connected, open a game and go to Mods.",
                    ))],
                ),
            ],
        ),
        category(
            "backups",
            t.pick("Cópias de segurança", "Backups"),
            "floppy",
            t.pick("Cópias dos mods de todos os jogos.", "Copies of the mods of every game."),
            backup::hub_sections(t, backup_settings, backup_list),
        ),
        category(
            "advanced",
            t.pick("Avançado", "Advanced"),
            "sliders",
            t.pick(
                "Ajustes que quase ninguém precisa mudar.",
                "Settings most people never need to change.",
            ),
            vec![section("", advanced(t, account, backup_settings))],
        ),
    ]
}

fn advanced(t: &UiText, account: &AccountState, backup_settings: &Value) -> Vec<Control> {
    let mut controls = vec![site_links::row(t), connection::temporary_switch(t, account)];
    if let Ok(path) = paths::addon_root() {
        controls.push(row(
            t.pick("Pasta de dados", "Data folder"),
            t.pick(
                "Onde o add-on guarda o que baixa e as listas de mods.",
                "Where the add-on keeps its downloads and mod lists.",
            ),
            vec![Control::FolderButton { label: t.pick("Abrir", "Open").into(), path }],
        ));
    }
    controls.push(row(
        t.pick("Voltar as cópias de segurança ao padrão", "Reset backups to default"),
        t.pick(
            "Desliga a cópia automática geral. As cópias feitas e a escolha de cada jogo ficam.",
            "Turns the general automatic copy off. Existing copies and each game's choice stay.",
        ),
        vec![danger(
            RESET_COPIES,
            t.pick("Redefinir", "Reset"),
            backup_settings["per_game"] == true,
            t.pick("Desligar a cópia automática geral?", "Turn off the general automatic copy?"),
        )],
    ));
    controls
}

pub(super) fn handle_action(
    svc: &mut Service,
    context: &Context,
    id: &str,
    t: &UiText,
) -> Result<Option<Value>, RpcError> {
    if id != RESET_COPIES {
        return Ok(None);
    }
    if context.game_id.is_some() || context.directory.is_some() {
        return Err(super::rpc_err(t.pick(
            "Use o Add-on Hub para redefinir esta preferência.",
            "Use the Add-on Hub to reset this preference.",
        )));
    }
    svc.rt.block_on(api::set_backup_settings(false)).map_err(|e| super::rpc_err(&e))?;
    Ok(Some(json!({ "ok": true })))
}
