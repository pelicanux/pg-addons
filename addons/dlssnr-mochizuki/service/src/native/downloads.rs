//! Downloading, checking, repairing and removing the backend.
use super::{error, runtime, RpcError, Service, Text, Value};
use peligames_addon_kit::{
    jobs::Report,
    managed::{Operation, Versions},
};
use peligames_dlssnr_mochizuki::backend_download::{self, Failure};
use std::path::{Path, PathBuf};

/// The beginning of the `id` of the buttons of the card.
pub(super) const ID: &str = "runtime";
const BACKEND: &str = "backend";

/// What the project answered the last time.
pub(super) struct Known {
    pub(super) latest: Option<String>,
    pub(super) checked: u64,
    recent: bool,
}

pub(super) fn known(root: &Path) -> Option<Known> {
    let versions = Versions::read(&versions_file(root))?;
    Some(Known {
        latest: versions.latest.get(BACKEND).map(|tag| number(tag).into()),
        checked: versions.checked,
        recent: versions.is_recent(),
    })
}

fn versions_file(root: &Path) -> PathBuf {
    root.join("latest-versions.json")
}

fn remember(root: &Path, tag: String) -> Result<(), String> {
    let versions = Versions::answered([(BACKEND.into(), tag)]);
    let saved = versions.save(&versions_file(root));
    saved.map_err(|error| error.to_string())
}

/// The number that people see: the name of the release without what is the same in all of them.
pub(super) fn number(version: &str) -> &str {
    let tag = tag(version);
    tag.strip_prefix('v').unwrap_or(tag)
}

fn tag(version: &str) -> &str {
    version.strip_suffix("-rdna4").unwrap_or(version)
}

/// Stops the download in progress. When it is too late, it goes on and its button says so.
pub(super) fn cancel(service: &Service, id: &str) -> bool {
    let ours = Operation::of(id) == Some((ID, Operation::Cancel));
    if ours {
        service.jobs.stop();
    }
    ours
}

/// `None` when the action is not about the backend.
pub(super) fn action(
    service: &Service,
    root: &Path,
    t: Text,
    id: &str,
) -> Result<Option<Value>, RpcError> {
    let operation = Operation::of(id).filter(|(component, _)| *component == ID);
    let Some((_, operation)) = operation else {
        return Ok(None);
    };
    let state = runtime::state(root).map_err(error)?;
    let stored = state.ready || state.incomplete;
    let answer = match operation {
        Operation::Check => check(service, root, t)?,
        Operation::Remove => {
            let removed = service.dispatch("runtime.remove", root.to_owned(), Value::Null)?;
            service.native.activity.forget(ID);
            removed
        }
        Operation::Download => {
            let current = state.current.as_deref().map(number);
            let latest = known(root).and_then(|known| known.latest);
            // An old page may still offer it; there is nothing left to get.
            if state.ready && !state.incomplete && current.is_some() && current == latest.as_deref()
            {
                return Ok(Some(Value::Null));
            }
            download(service, root, t, operation, None)?
        }
        Operation::Repair if stored => {
            // Imported files do not say which release they are: the newest takes their place.
            let current = state.current.filter(|own| own != runtime::IMPORTED);
            let current = current.map(|own| tag(&own).to_owned());
            download(service, root, t, operation, current)?
        }
        Operation::Repair | Operation::Cancel => Value::Null,
    };
    Ok(Some(answer))
}

fn download(
    service: &Service,
    root: &Path,
    t: Text,
    operation: Operation,
    tag: Option<String>,
) -> Result<Value, RpcError> {
    let (origin, root) = (service.native.origin.clone(), root.to_owned());
    service.native.activity.start(
        (&service.jobs, &service.runtime),
        &[ID],
        operation,
        move |report| async move {
            let package = backend_download::fetch(&*origin, tag.as_deref(), report).await;
            package.map_err(|failure| explain(t, failure))
        },
        move |package, report: Report| async move {
            report(peligames_addon_kit::protocol::TransferProgress {
                phase: "installing",
                ..Default::default()
            });
            let work = move || {
                backend_download::install(&root, &package)?;
                if operation == Operation::Download {
                    // Without it, the page only does not know that this is the newest.
                    let _ = remember(&root, package.tag);
                }
                Ok(())
            };
            let installed = tokio::task::spawn_blocking(work).await;
            let installed = installed.map_err(|error| Failure::Install(error.to_string()));
            installed
                .and_then(|own| own)
                .map_err(|failure| explain(t, failure))
        },
    )
}

fn check(service: &Service, root: &Path, t: Text) -> Result<Value, RpcError> {
    let (origin, root) = (service.native.origin.clone(), root.to_owned());
    service.native.activity.start(
        (&service.jobs, &service.runtime),
        &[ID],
        Operation::Check,
        move |_| async move {
            let latest = backend_download::latest(&*origin).await;
            let latest = latest.map_err(|failure| explain(t, failure))?;
            remember(&root, latest).map_err(|detail| explain(t, Failure::Install(detail)))
        },
        |(), _| async { Ok(()) },
    )
}

/// Opening the page in the Hub asks for the newest version when the last answer is old.
pub(super) fn check_if_old(service: &Service, root: &Path) {
    let recent = known(root).is_some_and(|known| known.recent);
    if recent || !service.native.activity.may_check(ID) {
        return;
    }
    let work = service.native.activity.begin(&[ID], Operation::Check);
    let (origin, root) = (service.native.origin.clone(), root.to_owned());
    service.runtime.spawn(async move {
        let latest = backend_download::latest(&*origin).await;
        let latest = latest.map_err(|failure| format!("{failure:?}"));
        work.finish(latest.and_then(|tag| remember(&root, tag)));
    });
}

fn explain(t: Text, failure: Failure) -> String {
    match failure {
        Failure::Network => t.get("failure_network"),
        Failure::Releases => t.get("failure_releases"),
        Failure::Checksum => t.get("failure_checksum"),
        Failure::Install(detail) => format!("{} ({detail})", t.get("failure_install")),
    }
}
