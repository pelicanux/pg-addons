//! Pages of a game whose mods the add-on cannot manage: the reason and the account.
use super::*;
use crate::commands::nexus_local::ContextSupport;
use controls::{category, section};

fn pages(t: &UiText, account: &api::AccountState, title: &str, reason: &str) -> Vec<ui::Category> {
    let reason = ui::Control::Callout {
        icon: "info-title".into(),
        title: title.into(),
        subtitle: reason.into(),
        items: Vec::new(),
        actions: Vec::new(),
    };
    vec![
        category(mods_tab::ID, "Mods", "mods", "", vec![section("", vec![reason])]),
        game_management::account_only(t, account),
    ]
}

/// A game without a mod module, or whose folder lacks the files that identify it.
pub(super) fn game(
    t: &UiText,
    account: &api::AccountState,
    context: &ui::Context,
    support: &ContextSupport,
) -> Vec<ui::Category> {
    if let Some(missing) = &support.incomplete {
        return pages(
            t,
            account,
            t.pick("O jogo não está completo nesta pasta", "The game is not complete in this folder"),
            &t.pick(
                "{name} tem suporte a mods, mas falta o arquivo {file}. Escolha o executável da pasta em que o jogo está instalado.",
                "{name} has mod support, but the file {file} is missing. Choose the executable in the folder where the game is installed.",
            )
            .replace("{name}", &missing.name)
            .replace("{file}", &missing.file),
        );
    }
    // The name the launcher shows, or the best one the folder offers.
    let name = context
        .game_name
        .as_deref()
        .filter(|name| !name.trim().is_empty())
        .or(support.detected_name.as_deref())
        .or_else(|| support.directory.file_name().and_then(|name| name.to_str()))
        .unwrap_or(t.pick("Este jogo", "This game"));
    pages(
        t,
        account,
        &format!("{name} {}", t.pick("ainda não tem suporte a mods", "has no mod support yet")),
        t.pick("O PeliGames ainda não sabe instalar mods neste jogo.", "PeliGames can't install mods for this game yet."),
    )
}

/// A game whose folder is unknown.
pub(super) fn without_folder(t: &UiText, account: &api::AccountState) -> Vec<ui::Category> {
    pages(
        t,
        account,
        t.pick("Falta a pasta do jogo", "The game folder is missing"),
        t.pick(
            "Escolha a pasta em que o jogo está instalado para poder usar mods.",
            "Choose the folder where the game is installed to use mods.",
        ),
    )
}
