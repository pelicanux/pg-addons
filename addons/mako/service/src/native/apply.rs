//! The only place that saves settings of a game: live when it is open, otherwise in a new launch.
use super::{fields, game::Game, Outcome};
use crate::Service;
use peligames_mako::{self as mako, settings::requires_dll, Failure, Settings};
use serde_json::{json, Value};
use std::path::Path;

/// Applies one control. A model that lacks the Lossless.dll waits in the draft without holding
/// the controls that have nothing to do with it.
pub(super) fn change(
    service: &Service,
    root: &Path,
    game: &Game,
    id: &str,
    value: &str,
) -> Outcome {
    if game.running && !fields::live(id) {
        return Err(Failure::Running.into());
    }
    let apply = |settings: &Settings| {
        let mut settings = settings.clone();
        fields::set(&mut settings, id, value).map(|()| settings)
    };
    let saved = apply(&game.saved)?;
    let turning_off = id == fields::ENABLED && value == "false";
    let pending = game.draft.pending.as_ref().filter(|_| !turning_off);
    let pending = pending.map(apply).transpose()?;
    if game.running {
        let profile = game.profile.as_ref().ok_or(Failure::NotEnabled)?;
        mako::profiles::update_live(root, profile.to_string_lossy().into(), saved)?;
        wait(service, game, pending);
        return Ok(Value::Null);
    }
    let related = fields::chooses_model(id);
    let mut wanted = pending.unwrap_or_else(|| saved.clone());
    if wanted.enabled && requires_dll(&wanted) {
        match game.find_dll(&wanted) {
            Some(dll) => wanted.dll = dll,
            None if related => {
                wait(service, game, Some(wanted));
                return Ok(Value::Null);
            }
            None => return save(service, root, game, saved, Some(wanted)),
        }
    }
    save(service, root, game, wanted, None)
}

fn wait(service: &Service, game: &Game, settings: Option<Settings>) {
    service
        .drafts
        .update(&game.key, |draft| draft.pending = settings);
}

/// Saves the settings of a closed game and leaves `waiting` in the draft.
pub(super) fn save(
    service: &Service,
    root: &Path,
    game: &Game,
    settings: Settings,
    waiting: Option<Settings>,
) -> Outcome {
    let outcome = write(root, game, settings)?;
    wait(service, game, waiting);
    Ok(outcome)
}

/// Writes the profile and answers the selection the host saves. The launch entrypoint receives
/// it back in `LaunchContext.settings`.
fn write(root: &Path, game: &Game, settings: Settings) -> Outcome {
    if settings.enabled {
        mako::support::constraints(&game.launch.options)?;
    }
    let directory = game.launch.directory.as_deref();
    let profile = mako::profiles::prepare(
        root,
        &game.key,
        &game.name,
        directory.unwrap_or(Path::new("")),
        settings,
        game.profile.as_deref(),
    )?;
    let settings = mako::profiles::read(root, &profile)?;
    let enabled = settings.enabled;
    let mut data = serde_json::to_value(settings).map_err(|e| e.to_string())?;
    data["profile"] = json!(profile);
    if let Some(directory) = directory {
        data["directory"] = json!(directory);
    }
    Ok(json!({"launch": {"selection": {"enabled": enabled, "data": data}}}))
}
