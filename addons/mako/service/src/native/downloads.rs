//! Downloading, checking, repairing and removing MAKO.
use super::{game::Game, game_view, Outcome, Text};
use crate::Service;
use peligames_addon_kit::{
    jobs::Report,
    managed::{Operation, Origin},
    protocol::TransferProgress,
};
use peligames_mako::{
    files,
    management::{self, InstallProgress, Progress},
    versions::{self, Release},
    Failure,
};
use serde_json::Value;
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

pub(super) const COMPONENT: &str = "mako";
/// The beginning of the `id` of the buttons of the card.
pub(super) const ID: &str = "runtime";
/// Followed by one of the kept versions.
pub(super) const REMOVE_VERSION: &str = "runtime.version.remove:";

/// Stops the download in progress. When it is too late, it goes on and its button says so.
pub(super) fn cancel(service: &Service, id: &str) -> bool {
    let ours = Operation::of(id) == Some((ID, Operation::Cancel));
    if ours {
        service.jobs.stop();
    }
    ours
}

pub(super) fn action(
    service: &Service,
    root: &Path,
    t: Text,
    game: Option<&Game>,
    id: &str,
) -> Outcome {
    let root = root.to_owned();
    if let Some(version) = id.strip_prefix(REMOVE_VERSION) {
        versions::remove_backup(&root, COMPONENT.into(), version.into())?;
        return Ok(Value::Null);
    }
    let operation = Operation::of(id).filter(|(component, _)| *component == ID);
    let (_, operation) = operation.ok_or_else(|| format!("Unknown MAKO control: {id}"))?;
    let stored = versions::stored(&root, COMPONENT)?;
    let ready = stored.as_ref().is_some_and(|own| own.complete);
    let (origin, activity) = (service.origin.clone(), &service.activity);
    let tasks = (&service.jobs, &service.runtime);
    let started = match (operation, stored) {
        (Operation::Remove, Some(_)) => {
            versions::uninstall(&root, COMPONENT.into())?;
            activity.forget(ID);
            return Ok(Value::Null);
        }
        (Operation::Check, _) => activity.start(
            tasks,
            &[ID],
            operation,
            move |_| async move {
                let answer = versions::check_updates(&*origin, &root, COMPONENT).await;
                answer.map_err(|e| t.explain(&e))
            },
            |(), _| async { Ok(()) },
        ),
        (Operation::Download, stored) => {
            let known = versions::known(&root, COMPONENT)?;
            // An old page may still offer it; there is nothing left to get.
            if ready && stored.is_some_and(|own| own.version == known.version) {
                return Ok(Value::Null);
            }
            let back = game.filter(|_| !ready).map(|game| game.key.clone());
            let (drafts, folder) = (service.drafts.clone(), root.clone());
            activity.start(
                tasks,
                &[ID],
                operation,
                move |report| async move {
                    // An update is the one that the page offered. The first download looks for the
                    // newest; without an answer, the version known to work is downloaded.
                    if !ready && !known.recent {
                        let _ = versions::check_updates(&*origin, &root, COMPONENT).await;
                    }
                    let fetched = fetch(&*origin, &root, &progress(t, report)).await;
                    fetched.map_err(|e| t.explain(&e))
                },
                move |fetched, report| async move {
                    let kept = keep(folder, fetched, progress(t, report)).await;
                    kept.map_err(|e| t.explain(&e))?;
                    if let Some(game) = back {
                        drafts.jump(&game, game_view::TAB);
                    }
                    Ok(())
                },
            )
        }
        (Operation::Repair, Some(stored)) => {
            let folder = versions::location(&root, COMPONENT, &stored.version)?;
            // Better to know it before the download.
            files::ensure_unloaded(&[folder])?;
            // Without the release of that version, the newest one takes its place.
            let release = match versions::published(&root, COMPONENT, &stored.version)? {
                Some(release) => release,
                None => newest(&root)?,
            };
            activity.start(
                tasks,
                &[ID],
                operation,
                move |report| async move {
                    let package = management::fetch(&*origin, &release, &progress(t, report)).await;
                    let package = package.map_err(|e| t.explain(&e))?;
                    Ok((release, Some(package)))
                },
                move |fetched, report| async move {
                    let kept = keep(root, fetched, progress(t, report)).await;
                    kept.map_err(|e| t.explain(&e))
                },
            )
        }
        // The files are already gone.
        _ => return Ok(Value::Null),
    };
    Ok(started.map_err(|_| Failure::Busy)?)
}

/// Opening the page in the Hub asks for the newest version when the last answer is old.
pub(super) fn check_if_old(service: &Service, root: &Path) {
    let recent = versions::known(root, COMPONENT).map_or(true, |known| known.recent);
    if recent || !service.activity.may_check(ID) {
        return;
    }
    let work = service.activity.begin(&[ID], Operation::Check);
    let (origin, root) = (service.origin.clone(), root.to_owned());
    service.runtime.spawn(async move {
        work.finish(versions::check_updates(&*origin, &root, COMPONENT).await);
    });
}

fn newest(root: &Path) -> Result<Release, String> {
    management::select(root, COMPONENT, &versions::known(root, COMPONENT)?.version)
}

/// A release and its package, which is not there when the version is already stored.
type Fetched = (Release, Option<Vec<u8>>);

async fn fetch(origin: &dyn Origin, root: &Path, progress: &Progress) -> Result<Fetched, String> {
    let release = newest(root)?;
    if versions::complete(root, COMPONENT, &release.version)? {
        return Ok((release, None));
    }
    let package = management::fetch(origin, &release, progress).await?;
    Ok((release, Some(package)))
}

/// Puts the release in use. It cannot be left half way.
async fn keep(
    root: PathBuf,
    (release, package): Fetched,
    progress: Progress,
) -> Result<(), String> {
    match package {
        Some(package) => {
            management::store(root, COMPONENT.into(), release, package, progress).await
        }
        None => versions::publish(&root, COMPONENT, &release),
    }
}

/// The launcher shows the phase as it comes.
fn progress(t: Text, report: Report) -> Progress {
    Arc::new(move |step: InstallProgress| {
        report(TransferProgress {
            phase: t.phase(step.phase),
            downloaded: step.downloaded,
            total: step.total,
        })
    })
}
