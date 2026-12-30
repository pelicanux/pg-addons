//! The button that starts a game with its mods, on the covers of the library.
use super::{mods_tab, rpc_code, rpc_err, UiText};
use crate::{
    commands::nexus_covers::{modded, LibraryGame},
    compat,
};
use peligames_addon_kit::protocol::{RpcError, ServiceContext};
use serde::Deserialize;
use serde_json::{json, Value};

#[derive(Deserialize)]
struct Params {
    host: ServiceContext,
    request: Request,
}

#[derive(Deserialize)]
struct Request {
    language: String,
    games: Vec<Game>,
}

#[derive(Deserialize)]
struct Game {
    id: String,
    directory: Option<std::path::PathBuf>,
}

/// Answers `native.covers`.
pub(super) fn answer(params: Value) -> Result<Value, RpcError> {
    let Params { host, request } =
        serde_json::from_value(params).map_err(|_| rpc_code(-32602, "Invalid covers request"))?;
    compat::paths::set_component_directory(&host.component_directory);
    let t = UiText::from_lang(&request.language);
    let library: Vec<_> = request
        .games
        .into_iter()
        .map(|game| LibraryGame { id: game.id, directory: game.directory })
        .collect();
    let games = modded(&library).map_err(|error| rpc_err(&error))?;
    let button = |running| match running {
        true => (mods_tab::STOP, t.pick("Parar", "Stop")),
        false => (mods_tab::LAUNCH, t.pick("Com mods", "With mods")),
    };
    let actions: Vec<_> = games
        .into_iter()
        .map(|game| {
            let (action, label) = button(game.running);
            json!({ "game": game.id, "action": action, "label": label, "running": game.running })
        })
        .collect();
    Ok(json!({ "actions": actions }))
}
