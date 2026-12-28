//! Downloading, checking, repairing and removing the packages, from any page that offers it.
use super::{
    Failure, Outcome, Screen, Text,
    controls::{button, card},
    game_view,
    messages::{explain, translated},
    record,
};
use crate::{
    Service,
    component::Package,
    download::{self, Progress, Wanted},
};
use peligames_addon_kit::{
    jobs::Stop,
    managed::{Operation, Work},
    native_ui::{Control, StatusTone},
    protocol::TransferProgress,
};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

const ANR: &str = "management.anr";
const RECORDER: &str = "management.recorder";

/// The beginning of the `id` of the buttons of a package in Manage.
pub(super) fn component(package: Package) -> &'static str {
    match package {
        Package::Anr => ANR,
        Package::Recorder => RECORDER,
    }
}

/// What a button asks for, when it is about a package.
pub(super) fn requested(id: &str) -> Option<(Package, Operation)> {
    match id {
        game_view::DOWNLOAD => return Some((Package::Anr, Operation::Download)),
        record::DOWNLOAD => return Some((Package::Recorder, Operation::Download)),
        _ => {}
    }
    let (name, operation) = Operation::of(id)?;
    let package = Package::ALL.into_iter().find(|own| component(*own) == name);
    Some((package?, operation))
}

pub(super) fn start(
    service: &Service,
    root: PathBuf,
    t: Text,
    package: Package,
    operation: Operation,
) -> Outcome<Value> {
    let name = component(package);
    if operation != Operation::Cancel {
        service.jobs.idle().map_err(|_| Failure::Busy)?;
    }
    let wanted = match operation {
        Operation::Download => Wanted::Newest,
        Operation::Repair => Wanted::Stored,
        Operation::Check => return check(service, root, t, package),
        Operation::Remove => {
            package.remove(&root)?;
            service.activity.forget(name);
            return Ok(Value::Null);
        }
        Operation::Cancel => {
            // When it is too late, the job goes on and its button says so.
            service.jobs.stop();
            return Ok(Value::Null);
        }
    };
    let origin = service.origin.clone();
    let work = service.activity.begin(&[name], operation);
    run(service, t, package, move |progress, stop| async move {
        let fetch = download::fetch(&*origin, &root, package, wanted, &progress);
        // Only the arrival can be stopped: the files are replaced in one go.
        let Some(fetched) = stop.during(fetch).await else {
            work.cancel();
            return Ok(());
        };
        let stored = fetched.and_then(|fetched| fetched.store(&root, &progress));
        let result = stored.map_err(|e| explain(t, &e));
        work.finish(result.clone());
        result
    })
}

/// One question is enough for every package: they come from the same releases.
fn ask(service: &Service) -> Work {
    let packages = Package::ALL.map(component);
    service.activity.begin(&packages, Operation::Check)
}

/// The card says that there was no answer; the reason goes to whoever asked.
fn answered(work: Work, answer: &Outcome<()>) {
    work.finish(answer.clone().map_err(|_| String::new()));
}

fn check(service: &Service, root: PathBuf, t: Text, package: Package) -> Outcome<Value> {
    let (origin, work) = (service.origin.clone(), ask(service));
    run(service, t, package, move |progress, stop| async move {
        progress(TransferProgress {
            phase: "checking",
            ..Default::default()
        });
        let Some(answer) = stop.during(download::check(&*origin, &root)).await else {
            work.cancel();
            return Ok(());
        };
        answered(work, &answer);
        answer.map_err(|e| explain(t, &e))
    })
}

/// Opening Manage in the Hub asks for the newest versions when the last answer is old.
pub(super) fn check_if_old(service: &Service, root: &Path) {
    let recent = download::versions(root).is_some_and(|versions| versions.is_recent());
    let may = |package| service.activity.may_check(component(package));
    if !recent && Package::ALL.into_iter().all(may) {
        let (origin, work, root) = (service.origin.clone(), ask(service), root.to_owned());
        service.runtime.spawn(async move {
            let answer = download::check(&*origin, &root).await;
            answered(work, &answer);
        });
    }
}

/// Starts a job that the button that was pressed can stop. The launcher follows it, and asks for
/// the screen again to show that it started.
fn run<F, Fut>(service: &Service, t: Text, package: Package, work: F) -> Outcome<Value>
where
    F: FnOnce(Progress, Stop) -> Fut,
    Fut: Future<Output = Result<(), String>> + Send + 'static,
{
    let cancel = Operation::Cancel.id(component(package));
    let started = |progress, stop| {
        let work = work(translated(t, progress), stop);
        async move { work.await.map(|()| Value::Null) }
    };
    let job = service
        .jobs
        .start_stoppable(&service.runtime, &cancel, started);
    let job = job.map_err(|_| Failure::Busy)?;
    Ok(json!({"job": job, "refresh": true}))
}

/// The card of a page that cannot go on without the package.
pub(super) fn needed(
    screen: &Screen,
    package: Package,
    id: &str,
    [title, text]: [&'static str; 2],
) -> Control {
    let t = screen.t;
    let status = screen.activity.status(component(package));
    let (icon, tone, text, label) = match &status.failed {
        Some((_, reason)) => (
            "runner-warning",
            StatusTone::Danger,
            reason.as_str(),
            "retry",
        ),
        None => {
            let text = status.cancelled.map_or(text, |_| "cancelled");
            ("download", StatusTone::Accent, t.get(text), "download")
        }
    };
    let button = button(id, t.get(label), status.working.is_none());
    card(icon, tone, t.get(title), text, Some(button))
}
