//! Downloading, repairing and removing the recorder of the add-on.
use super::{available, game::Game, management, refusal::refuse, Text};
use crate::service::{error, Service};
use peligames_addon_kit::{
    jobs::Report,
    managed::Operation,
    protocol::{RpcError, TransferProgress},
};
use peligames_gpu_screen_recorder::capture_runtime;
use serde_json::Value;
use std::sync::Arc;

/// The beginning of the `id` of the buttons of the card.
pub(super) const ID: &str = "runtime";

pub(super) fn action(
    service: &Service,
    t: Text,
    game: Option<&Game>,
    id: &str,
) -> Result<Value, RpcError> {
    let operation = Operation::of(id).filter(|(component, _)| *component == ID);
    let (_, operation) = operation.ok_or_else(|| error("Unknown recorder action"))?;
    if operation == Operation::Cancel {
        // When it is too late, the job goes on and its button says so.
        service.jobs.stop();
        return Ok(Value::Null);
    }
    if !service.idle() || service.native.start.pending().is_some() {
        return Err(error(t.get("manage_locked")));
    }
    available(service, &t)?;
    match operation {
        Operation::Download | Operation::Repair => download(service, t, game, operation),
        Operation::Remove => {
            let removed = capture_runtime::remove(|| !service.idle());
            service.native.recorder_changed();
            removed.map_err(|detail| {
                refuse(service, &t, game, management::ID, "remove_failed", detail)
            })?;
            service.native.activity.forget(ID);
            Ok(Value::Null)
        }
        // There is no origin to ask: the add-on says which version to use.
        Operation::Check | Operation::Cancel => Ok(Value::Null),
    }
}

fn download(
    service: &Service,
    t: Text,
    game: Option<&Game>,
    operation: Operation,
) -> Result<Value, RpcError> {
    let recorder = management::Recorder::find(service);
    if operation == Operation::Download && matches!(recorder, management::Recorder::Managed) {
        // An old page may still offer it; there is nothing left to get.
        return Ok(Value::Null);
    }
    let owner = game.map(|game| game.key.clone());
    // Only the first download continues to the capture tab; a repair stays here.
    let next = owner.clone().filter(|_| !recorder.ready());
    let (source, installer) = (service.recorder.clone(), service.recorder.clone());
    let (state, manager) = (service.native.clone(), service.manager.clone());
    // The card says what to do; what went wrong stays behind an icon.
    let refusal = state.refusal.clone();
    let failed = move |key: &str, detail: String| {
        refusal.note(owner.clone(), management::ID, detail);
        t.get(key)
    };
    let not_kept = failed.clone();
    service.native.activity.start(
        (&service.jobs, &service.runtime),
        &[ID],
        operation,
        move |report| async move {
            let fetched = source.fetch(translated(t, report)).await;
            fetched.map_err(|detail| failed("download_failed", detail))
        },
        move |package, report| async move {
            let active = move || manager.status().phase != "idle";
            let kept = installer.keep(package, translated(t, report), active);
            let kept = kept.await;
            state.recorder_changed();
            kept.map_err(|detail| not_kept("install_failed", detail))?;
            state.announce_download(next);
            Ok(())
        },
    )
}

/// The launcher shows the phase as it comes.
fn translated(t: Text, report: Report) -> Report {
    Arc::new(move |step| {
        let phase = match step.phase {
            "downloading" => "phase_downloading",
            _ => "phase_installing",
        };
        report(TransferProgress {
            phase: t.lasting(phase),
            ..step
        })
    })
}
