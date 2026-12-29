//! Lifecycle of an asynchronous install or mod activation.
use super::{install_sequence, Service};
use crate::commands::{nexus_busy, nexus_progress};
use peligames_addon_kit::{jobs::Status, protocol::{RpcError, TransferProgress}};
use serde_json::{json, Value};
use std::future::Future;

pub(super) fn start(
    service: &mut Service,
    advance_sequence: bool,
    work: impl Future<Output = Result<(), String>> + Send + 'static,
) -> Result<Option<Value>, RpcError> {
    let id = run(service, nexus_busy::long(work))?;
    if advance_sequence {
        service.install_job = Some(id);
    }
    Ok(Some(json!({ "job": id })))
}

/// For work that says by itself which of its parts are long, so that the pages follow the others.
pub(super) fn run(
    service: &mut Service,
    work: impl Future<Output = Result<(), String>> + Send + 'static,
) -> Result<u64, RpcError> {
    service.jobs.start(&service.rt, move |report| async move {
        nexus_progress::track(report, work).await?;
        Ok(json!({ "ok": true }))
    })
}

/// Several deployments run as one operation, announced by a fixed label.
pub(super) fn start_labelled(
    service: &mut Service,
    label: &'static str,
    work: impl Future<Output = Result<(), String>> + Send + 'static,
) -> Result<Option<Value>, RpcError> {
    let id = service.jobs.start(&service.rt, move |report| async move {
        report(TransferProgress { phase: label, downloaded: 0, total: None });
        nexus_busy::long(work).await?;
        Ok(json!({ "ok": true }))
    })?;
    Ok(Some(json!({ "job": id })))
}

pub(super) fn settle(service: &mut Service, status: &Status) {
    if status.done && service.install_job == Some(status.id) {
        service.install_job = None;
        if status.error.is_none() {
            install_sequence::finished_step(service);
        }
    }
}

/// Opens what the finished job left to decide. Reads the package, so it needs the turn of a request.
pub(super) fn settle_arrival(service: &mut Service) {
    if service.jobs.idle().is_ok() {
        if let Some(arrival) = service.arrival.take() {
            install_sequence::arrived(service, arrival);
        }
    }
}
