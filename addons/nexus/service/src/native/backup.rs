//! Copies of the managed mods: automatic per game, on disk and as a `.zip`.
use super::{
    controls::{button, danger, row, section, switch, text},
    local_time, rpc_err, safe_id, Service, UiText,
};
use crate::commands::{
    api::{self, GameView},
    mod_backup::Report,
};
use peligames_addon_kit::{
    native_ui::{Control, Section},
    protocol::RpcError,
};
use serde_json::{json, Value};

const GAME_SWITCH: &str = "backup.game.";
const GAME_DELETE: &str = "backup.game_del.";

/// Hub page: the general choice, every copy and the `.zip` with all of them.
pub(super) fn hub_sections(t: &UiText, settings: &Value, list: &Value) -> Vec<Section> {
    let games: Vec<&Value> = list
        .as_array()
        .into_iter()
        .flatten()
        .filter(|entry| entry["has_mods"] == true || entry["updated"].is_u64())
        .collect();
    let mut copies: Vec<Control> = games.iter().map(|entry| hub_game(t, entry)).collect();
    if copies.is_empty() {
        copies.push(text(t.pick("Os jogos com mods aparecem aqui.", "Games with mods show up here.")));
    }
    vec![
        section(
            "",
            vec![row(
                t.pick("Guardar uma cópia dos mods de cada jogo", "Keep a copy of each game's mods"),
                t.pick(
                    "A cópia fica na pasta do jogo e volta sozinha se você reinstalar o sistema.",
                    "The copy stays in the game folder and comes back if you reinstall your system.",
                ),
                vec![switch("backup.per_game", settings["per_game"] == true, true)],
            )],
        ),
        section(t.pick("Jogos", "Games"), copies),
        section(
            t.pick("Todos os jogos", "Every game"),
            vec![
                row(
                    t.pick("Exportar tudo", "Export everything"),
                    t.pick(
                        "Um arquivo .zip com os mods de todos os jogos, para guardar ou levar a outro computador.",
                        "One .zip file with the mods of every game, to keep or take to another computer.",
                    ),
                    vec![picker("backup.export_zip", t.pick("Escolher pasta", "Choose folder"), None)],
                ),
                row(
                    t.pick("Restaurar de um .zip", "Restore from a .zip"),
                    t.pick("Use um arquivo exportado pelo PeliGames.", "Use a file exported by PeliGames."),
                    vec![picker("backup.restore_zip", t.pick("Escolher arquivo", "Choose file"), Some("zip"))],
                ),
                row(
                    t.pick("Excluir todas as cópias", "Delete every copy"),
                    t.pick("Os mods instalados ficam.", "Installed mods stay."),
                    vec![danger(
                        "backup.delete_all",
                        t.pick("Excluir todas", "Delete all"),
                        !games.is_empty(),
                        t.pick(
                            "Excluir as cópias de todos os jogos e desligar a cópia automática?",
                            "Delete the copies of every game and turn automatic copies off?",
                        ),
                    )],
                ),
            ],
        ),
    ]
}

fn hub_game(t: &UiText, entry: &Value) -> Control {
    let id = entry["game_id"].as_str().unwrap_or_default();
    let name = entry["name"].as_str().filter(|name| !name.is_empty()).unwrap_or(id);
    row(name, &status(t, entry), vec![delete_button(t, entry, id)])
}

/// Page of one game: only what belongs to it.
pub(super) fn game_section(t: &UiText, game: &GameView, list: &Value) -> Section {
    let missing = Value::Null;
    let entry = list
        .as_array()
        .and_then(|list| list.iter().find(|entry| entry["game_id"] == game.id.as_str()))
        .unwrap_or(&missing);
    let mut hint = status(t, entry);
    if entry["choice"].is_null() {
        hint.push_str(t.pick(" · Segue a opção geral do Add-on Hub", " · Follows the general option in the Add-on Hub"));
    }
    section(
        t.pick("Cópia de segurança deste jogo", "Backup of this game"),
        vec![
            row(
                t.pick("Guardar uma cópia dos mods", "Keep a copy of the mods"),
                &hint,
                vec![switch(&format!("{GAME_SWITCH}{}", safe_id(&game.id)), entry["enabled"] == true, true)],
            ),
            row(
                t.pick("Procurar cópia na pasta do jogo", "Look for a copy in the game folder"),
                t.pick(
                    "Traz de volta os mods depois de reinstalar o sistema ou trocar o jogo de lugar.",
                    "Brings the mods back after reinstalling your system or moving the game.",
                ),
                vec![button("backup.recover_dir", t.pick("Procurar", "Look"), !game.directory.is_empty())],
            ),
            row(
                t.pick("Excluir a cópia", "Delete the copy"),
                t.pick("Os mods instalados ficam.", "Installed mods stay."),
                vec![delete_button(t, entry, &game.id)],
            ),
        ],
    )
}

fn delete_button(t: &UiText, entry: &Value, game_id: &str) -> Control {
    danger(
        &format!("{GAME_DELETE}{}", safe_id(game_id)),
        t.pick("Excluir", "Delete"),
        entry["updated"].is_u64() || entry["enabled"] == true,
        t.pick(
            "Excluir a cópia deste jogo e desligar a cópia automática dele?",
            "Delete this game's copy and turn its automatic copy off?",
        ),
    )
}

fn status(t: &UiText, entry: &Value) -> String {
    if let Some(error) = entry["error"].as_str().filter(|error| !error.is_empty()) {
        return error.into();
    }
    if entry["updating"] == true {
        return t.pick("Atualizando a cópia…", "Updating the copy…").into();
    }
    let Some(updated) = entry["updated"].as_u64().and_then(|seconds| local_time::date_time(seconds, t.pt)) else {
        return t.pick("Ainda sem cópia", "No copy yet").into();
    };
    let mut status = format!("{} {updated}", t.pick("Última cópia:", "Last copy:"));
    if let Some(size) = entry["size"].as_u64() {
        status.push_str(&format!(" · {}", super::format_bytes(size)));
    }
    if entry["enabled"] != true {
        status.push_str(t.pick(" · cópia automática desligada", " · automatic copy off"));
    }
    status
}

fn picker(id: &str, label: &str, extension: Option<&str>) -> Control {
    Control::FilePicker {
        id: id.into(),
        label: label.into(),
        hint: String::new(),
        extensions: extension.into_iter().map(str::to_owned).collect(),
        directory: extension.is_none(),
        enabled: true,
    }
}

/// The result in words, followed by every warning of the operation.
fn with_warnings(message: String, report: &Report) -> String {
    report.warnings.iter().fold(message, |message, warning| format!("{message}\n{warning}"))
}

fn exported(t: &UiText, report: &Report) -> String {
    with_warnings(format!("{} {}", t.pick("Cópia salva em", "Backup saved to"), report.path), report)
}

pub(super) fn restored(t: &UiText, report: &Report) -> String {
    let (restored, skipped) = (report.restored, report.skipped);
    let message = match (restored, skipped, t.pt) {
        (0, 0, true) => "Nenhuma cópia foi restaurada.".into(),
        (0, 0, false) => "No copy was restored.".into(),
        (_, 0, true) => format!("Jogos restaurados: {restored}."),
        (_, 0, false) => format!("Games restored: {restored}."),
        (_, _, true) => format!("Jogos restaurados: {restored}. Já estavam no PeliGames: {skipped}."),
        (_, _, false) => format!("Games restored: {restored}. Already in PeliGames: {skipped}."),
    };
    with_warnings(message, report)
}

fn recovered(t: &UiText, report: &Report) -> String {
    let message = if report.restored > 0 {
        t.pick("Os mods desta cópia voltaram.", "The mods in this copy are back.")
    } else if report.skipped > 0 {
        t.pick("Os mods desta cópia já estão no PeliGames.", "The mods in this copy are already in PeliGames.")
    } else {
        t.pick("Nenhuma cópia encontrada na pasta do jogo.", "No copy found in the game folder.")
    };
    with_warnings(message.into(), report)
}

/// Actions available without a game in the context.
pub(super) fn handle_action(svc: &mut Service, id: &str, val: &str, t: &UiText) -> Result<Option<Value>, RpcError> {
    let note = if let Some(sid) = id.strip_prefix(GAME_DELETE) {
        let list = svc.rt.block_on(api::backup_status(None)).unwrap_or_default();
        let game_id = list
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|entry| entry["game_id"].as_str())
            .find(|game_id| safe_id(game_id) == sid)
            .unwrap_or(sid);
        svc.rt.block_on(api::delete_game_backup(game_id)).map_err(|e| rpc_err(&e))?;
        Some(
            t.pick("Cópia excluída. A cópia automática deste jogo está desligada.", "Copy deleted. This game's automatic copy is off.")
                .into(),
        )
    } else {
        match id {
            "backup.delete_all" => {
                svc.rt.block_on(api::delete_all_backups()).map_err(|e| rpc_err(&e))?;
                Some(t.pick("Cópias excluídas. A cópia automática está desligada.", "Copies deleted. Automatic copies are off.").into())
            }
            "backup.per_game" => {
                svc.rt.block_on(api::set_backup_settings(val == "true")).map_err(|e| rpc_err(&e))?;
                None
            }
            "backup.export_zip" => {
                Some(exported(t, &svc.rt.block_on(api::create_backup_zip(val)).map_err(|e| rpc_err(&e))?))
            }
            "backup.restore_zip" => {
                Some(restored(t, &svc.rt.block_on(api::restore_backup_zip(val)).map_err(|e| rpc_err(&e))?))
            }
            _ => return Ok(None),
        }
    };
    if note.is_some() {
        svc.state.note = note;
    }
    Ok(Some(json!({ "ok": true })))
}

pub(super) fn handle_game_action(
    svc: &mut Service,
    game_id: &str,
    id: &str,
    val: &str,
    t: &UiText,
) -> Result<Option<Value>, RpcError> {
    if id.starts_with(GAME_SWITCH) {
        svc.rt.block_on(api::set_game_backup(game_id, val == "true")).map_err(|e| rpc_err(&e))?;
    } else if id == "backup.recover_dir" {
        if let Some(game) = svc.rt.block_on(api::get_game(game_id)).map_err(|e| rpc_err(&e))? {
            let report = svc.rt.block_on(api::recover_from_disk(&game.directory)).map_err(|e| rpc_err(&e))?;
            svc.state.note = Some(recovered(t, &report));
        }
    } else {
        return Ok(None);
    }
    Ok(Some(json!({ "ok": true })))
}
