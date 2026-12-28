//! File counts produced by deployment and forwarded to the current add-on job.
use peligames_addon_kit::protocol::TransferProgress;
use std::{
    future::Future,
    sync::Arc,
    time::{Duration, Instant},
};

type Report = Arc<dyn Fn(TransferProgress) + Send + Sync>;

tokio::task_local! {
    static REPORT: Option<Report>;
}

pub(crate) async fn track<T>(report: Report, work: impl Future<Output = T>) -> T {
    REPORT.scope(Some(report), work).await
}

/// A blocking worker must inherit the progress sink of the operation that spawned it.
pub(super) fn with_report<T>(work: impl FnOnce() -> T) -> impl FnOnce() -> T {
    let report = REPORT.try_with(Clone::clone).ok().flatten();
    move || REPORT.sync_scope(report, work)
}

pub(super) struct Reporter {
    report: Option<Report>,
    phase: &'static str,
    total: usize,
    last: Option<Instant>,
}

impl Reporter {
    pub(super) fn new(phase: &'static str, total: usize) -> Self {
        let mut reporter = Self {
            report: REPORT.try_with(Clone::clone).ok().flatten(),
            phase,
            total,
            last: None,
        };
        reporter.completed(0);
        reporter
    }

    pub(super) fn completed(&mut self, done: usize) {
        let Some(report) = &self.report else { return };
        if done < self.total
            && self
                .last
                .is_some_and(|time| time.elapsed() < Duration::from_millis(100))
        {
            return;
        }
        self.last = Some(Instant::now());
        report(TransferProgress {
            phase: self.phase,
            downloaded: done as u64,
            total: (self.total > 0).then_some(self.total as u64),
        });
    }
}
