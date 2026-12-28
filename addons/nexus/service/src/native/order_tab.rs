//! `Ordem de carga` category: only in games where the order of the files is a choice.
mod archives;
mod bg3;
mod plugins;
use super::{
    controls::{self, text},
    Service, UiState, UiText,
};
use crate::commands::api::{self, GameView};
use peligames_addon_kit::{native_ui::Category, protocol::RpcError};
use serde_json::Value;

/// The list of the kind of order the game uses.
#[derive(Default)]
pub(super) struct Order {
    list: Option<Value>,
    loot: Option<Value>,
}

impl Order {
    pub(super) fn read(rt: &tokio::runtime::Runtime, game: &GameView) -> Self {
        let list = match game.load_order_kind.as_str() {
            "bethesda" => rt.block_on(api::plugins(&game.id)),
            "baldurs_gate3" => rt.block_on(api::load_order(&game.id)),
            "archive_list" => rt.block_on(api::archive_order(&game.id)),
            _ => return Self::default(),
        };
        let loot = (game.load_order_kind == "bethesda").then(|| rt.block_on(api::loot_status(&game.id)).ok());
        Self { list: list.ok(), loot: loot.flatten().filter(|loot| loot["supported"] == true) }
    }
}

pub(super) fn category(t: &UiText, state: &UiState, game: &GameView, order: &Order) -> Option<Category> {
    if !matches!(game.load_order_kind.as_str(), "bethesda" | "baldurs_gate3" | "archive_list") {
        return None;
    }
    let sections = match (&order.list, game.load_order_kind.as_str()) {
        (Some(list), "bethesda") => plugins::sections(t, game, list, order.loot.as_ref(), &state.plugins),
        (Some(list), "baldurs_gate3") => bg3::sections(t, game, list),
        (Some(list), _) => vec![archives::section_of(t, list, game.running)],
        (None, _) => vec![controls::section(
            "",
            vec![text(t.pick(
                "Não foi possível ler a ordem de carga deste jogo.",
                "This game's load order could not be read.",
            ))],
        )],
    };
    Some(Category {
        hide_header: true,
        ..controls::category("order", t.pick("Ordem de carga", "Load order"), "list", "", sections)
    })
}

pub(super) fn handle_action(
    svc: &mut Service,
    game_id: &str,
    id: &str,
    val: &str,
    t: &UiText,
) -> Result<Option<Value>, RpcError> {
    if let Some(done) = plugins::handle_action(svc, game_id, id, val)? {
        return Ok(Some(done));
    }
    if let Some(done) = archives::handle_action(svc, game_id, id)? {
        return Ok(Some(done));
    }
    bg3::handle_action(svc, game_id, id, val, t)
}
