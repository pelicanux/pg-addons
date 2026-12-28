//! Downloading, checking, repairing and removing the component.
use super::{component, errors, game_view, Context, RpcError, Service, Text, Value};
use peligames_addon_kit::{
    managed::{Operation, Origin},
    protocol::TransferProgress,
};
use peligames_afmf::{
    download::{self, Progress},
    releases::{self, Release},
    runtime,
};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

/// The beginning of the `id` of the buttons of the card.
pub(super) const ID: &str = "runtime";
/// Followed by one of the kept versions.
pub(super) const SELECT: &str = "runtime.select.";
pub(super) const REMOVE: &str = "runtime.remove.";

/// Stopping the job in progress, which nothing else can hold back.
pub(super) fn stops(id: &str) -> bool {
    Operation::of(id) == Some((ID, Operation::Cancel))
}

pub(super) fn action(
    service: &Service,
    root: PathBuf,
    context: &Context,
    t: Text,
    id: &str,
) -> Result<Value, RpcError> {
    if stops(id) {
        // When it is too late, the job goes on and its button says so.
        service.jobs.stop();
        return Ok(Value::Null);
    }
    let busy = |e: RpcError| errors::explain(t, "error_busy", &e.message);
    service.jobs.idle().map_err(busy)?;
    let files = |e: String| errors::explain(t, "error_files", &e);
    if let Some(version) = id.strip_prefix(SELECT) {
        component::select(&root, version).map_err(files)?;
        return Ok(Value::Null);
    }
    if let Some(version) = id.strip_prefix(REMOVE) {
        component::remove(&root, version).map_err(files)?;
        return Ok(Value::Null);
    }
    let state = component::state(&root).map_err(files)?;
    let stored = state.stored().map(str::to_owned);
    let operation = Operation::of(id).filter(|(component, _)| *component == ID);
    let (_, operation) = operation.ok_or_else(|| super::error("Unknown AFMF operation"))?;
    let (origin, activity) = (service.origin.clone(), &service.native.activity);
    let tasks = (&service.jobs, &service.runtime);
    let started = match (operation, stored) {
        (Operation::Remove, Some(version)) => {
            component::remove(&root, &version).map_err(files)?;
            activity.forget(ID);
            return Ok(Value::Null);
        }
        (Operation::Check, _) => activity.start(
            tasks,
            &[ID],
            operation,
            move |progress| async move {
                refresh(&*origin, &root, true, &translated(t, progress))
                    .await
                    .map_err(|e| errors::text(t, "error_check", &e))
            },
            |(), _| async { Ok(()) },
        ),
        (Operation::Download, _) => {
            // An old page may still offer it; there is nothing left to get.
            if state.ready && state.newest() == state.current {
                return Ok(Value::Null);
            }
            let first = !state.ready;
            let (screens, context) = (service.native.clone(), context.clone());
            let folder = root.clone();
            activity.start(
                tasks,
                &[ID],
                operation,
                move |progress| async move {
                    let progress = translated(t, progress);
                    // An update is the one that the page offered. The first download looks for the
                    // newest; without an answer, the version known to work is downloaded.
                    if first {
                        let _ = refresh(&*origin, &root, false, &progress).await;
                    }
                    let release = component::state(&root)
                        .and_then(|state| download::stored_release(&root, state.newest()))
                        .map_err(|e| errors::text(t, "error_files", &e))?;
                    fetch(&*origin, &root, t, release, false, &progress).await
                },
                move |fetched, progress| async move {
                    keep(folder, t, fetched, &translated(t, progress)).await?;
                    if first {
                        screens.next_view(&context, |next| next.category = Some(game_view::ID));
                    }
                    Ok(())
                },
            )
        }
        (Operation::Repair, Some(version)) => {
            let folder = runtime::location(&root, &version).map_err(files)?;
            // Better to know it before the download.
            peligames_addon_kit::files::ensure_unmapped(&[folder]).map_err(files)?;
            // Without the release of that version, the newest one takes its place.
            let release = download::stored_release(&root, &version)
                .or_else(|_| download::stored_release(&root, state.newest()))
                .map_err(files)?;
            let folder = root.clone();
            activity.start(
                tasks,
                &[ID],
                operation,
                move |progress| async move {
                    fetch(&*origin, &root, t, release, true, &translated(t, progress)).await
                },
                move |fetched, progress| async move {
                    keep(folder, t, fetched, &translated(t, progress)).await
                },
            )
        }
        // The files are already gone.
        _ => return Ok(Value::Null),
    };
    started.map_err(busy)
}

/// Opening the page in the Hub asks for the newest version when the last answer is old.
pub(super) fn check_if_old(service: &Service, root: &Path) {
    let activity = &service.native.activity;
    if releases::recent(root) || !activity.may_check(ID) {
        return;
    }
    let work = activity.begin(&[ID], Operation::Check);
    let (origin, root) = (service.origin.clone(), root.to_owned());
    service.runtime.spawn(async move {
        let answer = releases::check(&*origin, &root, true).await;
        work.finish(answer.map(|_| ()));
    });
}

/// Asks for the newest release; without `force`, a recent answer is enough.
async fn refresh(
    origin: &dyn Origin,
    root: &Path,
    force: bool,
    progress: &Progress,
) -> Result<(), String> {
    progress(TransferProgress {
        phase: "checking",
        ..Default::default()
    });
    releases::check(origin, root, force).await.map(|_| ())
}

/// A release and its package, which is not there when the version is already stored.
type Fetched = (Release, Option<Vec<u8>>);

async fn fetch(
    origin: &dyn Origin,
    root: &Path,
    t: Text,
    release: Release,
    again: bool,
    progress: &Progress,
) -> Result<Fetched, String> {
    let stored = runtime::location(root, &release.version)
        .map_err(|e| errors::text(t, "error_files", &e))?;
    if !again && runtime::validate(&stored).is_ok() {
        return Ok((release, None));
    }
    let package = download::fetch(origin, &release, progress)
        .await
        .map_err(|e| errors::text(t, "error_download", &e))?;
    Ok((release, Some(package)))
}

/// Puts the release in use. It cannot be left half way.
async fn keep(
    root: PathBuf,
    t: Text,
    (release, package): Fetched,
    progress: &Progress,
) -> Result<(), String> {
    let kept = match package {
        Some(package) => download::store(root, release, package, progress).await,
        None => component::select(&root, &release.version).map(|_| ()),
    };
    kept.map_err(|e| errors::text(t, "error_files", &e))
}

/// The launcher shows the phase as it comes.
fn translated(t: Text, progress: Progress) -> Progress {
    Arc::new(move |step| {
        let phase = match step.phase {
            "checking" => "phase_checking",
            "connecting" => "phase_connecting",
            "downloading" => "phase_downloading",
            "verifying" => "phase_verifying",
            _ => "phase_extracting",
        };
        progress(TransferProgress {
            phase: t.get(phase),
            ..step
        })
    })
}
