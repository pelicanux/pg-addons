//! `Gerenciar` category of the game page (`Target::GameMods`).
use super::{
    backup, connection,
    controls::{self, danger, row, section},
    rpc_err, Service, UiText,
};
use crate::commands::api::{self, AccountState, GameView};
use peligames_addon_kit::{
    native_ui::{Category, Control, Section},
    protocol::RpcError,
};
use serde_json::{json, Value};

fn page(t: &UiText, hint: &str, sections: Vec<Section>) -> Category {
    controls::category("management", t.pick("Gerenciar", "Manage"), "settings", hint, sections)
}

/// Without a supported game, the account is all there is to manage.
pub(super) fn account_only(t: &UiText, account: &AccountState) -> Category {
    page(t, "", vec![section("", vec![connection::card(t, account)])])
}

pub(super) fn category(t: &UiText, account: &AccountState, game: &GameView, backup_list: &Value) -> Category {
    page(
        t,
        t.pick("Conta, cópia de segurança e restauração deste jogo.", "Account, backup and restoration of this game."),
        vec![
            section("", vec![connection::summary(t, account)]),
            backup::game_section(t, game, backup_list),
            section(t.pick("Este jogo", "This game"), this_game(t, game)),
            section(
                t.pick("Restaurar", "Restore"),
                vec![row(
                    t.pick("Restaurar o jogo ao original", "Restore the original game"),
                    t.pick(
                        "Tira todos os mods e apaga os arquivos deles. Seus saves, perfis e cópias de segurança ficam.",
                        "Removes every mod and its files. Your saves, profiles and backups stay.",
                    ),
                    vec![danger(
                        "mgmt.reset_game",
                        t.pick("Restaurar", "Restore"),
                        !game.running,
                        t.pick("Tirar todos os mods deste jogo e apagar os arquivos deles?", "Remove every mod of this game and its files?"),
                    )],
                )],
            ),
        ],
    )
}

fn this_game(t: &UiText, game: &GameView) -> Vec<Control> {
    let domain = if game.nexus_domain.is_empty() {
        t.pick("Ainda não escolhido. O catálogo pergunta ao abrir.", "Not chosen yet. The catalog asks when it opens.")
    } else {
        &game.nexus_domain
    };
    vec![
        row(
            t.pick("Pasta do jogo", "Game folder"),
            &game.directory,
            vec![Control::FolderButton {
                label: t.pick("Abrir", "Open").into(),
                path: game.directory.clone().into(),
            }],
        ),
        row(t.pick("Jogo no Nexus", "Game on Nexus"), domain, Vec::new()),
    ]
}

pub(super) fn handle_action(svc: &mut Service, game_id: &str, id: &str, t: &UiText) -> Result<Option<Value>, RpcError> {
    if id != "mgmt.reset_game" {
        return Ok(None);
    }
    svc.rt.block_on(api::reset_game(game_id)).map_err(|e| rpc_err(&e))?;
    svc.state.note = Some(
        t.pick("Pronto: o jogo voltou ao original, sem mods.", "Done: the game is back to its original files, without mods.")
            .into(),
    );
    Ok(Some(json!({ "ok": true })))
}
