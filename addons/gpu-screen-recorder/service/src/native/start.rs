//! A capture start in progress. It never returns to the launcher as a job, because the
//! launcher holds other actions until a job ends and "Cancel" has to get through.
use crate::service::Service;
use peligames_gpu_screen_recorder::{
    capture::{CaptureOptions, CaptureStatus},
    failure::{Failure, FailureKind},
};
use std::{
    sync::{Arc, Mutex, MutexGuard},
    time::{Duration, Instant},
};

#[derive(Clone)]
pub(super) struct Pending {
    pub(super) key: String,
    pub(super) name: String,
}

#[derive(Default)]
struct Attempt {
    pending: Option<Pending>,
    failure: Option<(String, Failure)>,
    /// Kind of the last capture, wherever it was started.
    replay: bool,
    /// Recorder message already dismissed; the recorder keeps it until the next start.
    dismissed: Option<String>,
    /// A capture was announced while this start was pending.
    announced: bool,
}

fn busy(failure: &Failure) -> bool {
    failure.kind == FailureKind::Busy
}

/// Something went wrong and the person has not reacted yet.
pub(super) enum Problem {
    Start(Failure),
    /// The capture had started and ended by itself.
    Interrupted(String),
}

#[derive(Clone, Default)]
pub(crate) struct Start(Arc<Mutex<Attempt>>);

impl Start {
    fn attempt(&self) -> MutexGuard<'_, Attempt> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub(super) fn pending(&self) -> Option<Pending> {
        self.attempt().pending.clone()
    }

    /// Kind of capture that "Try again" repeats.
    pub(super) fn replay(&self) -> bool {
        self.attempt().replay
    }

    /// Follows every capture, also those started by a shortcut inside the game: an older
    /// failure no longer matters once another capture begins, and "busy" no longer matters
    /// once the capture that kept the recorder busy ends.
    pub(crate) fn observe(&self, status: &CaptureStatus) {
        let mut attempt = self.attempt();
        attempt.announced |= attempt.pending.is_some();
        if status.phase == "idle" {
            attempt.failure.take_if(|(_, failure)| busy(failure));
            return;
        }
        attempt.failure = None;
        attempt.dismissed = None;
        attempt.replay = status.replay;
    }

    /// Returns false when another start has not finished yet.
    fn begin(&self, options: &CaptureOptions, replay: bool) -> bool {
        let mut attempt = self.attempt();
        if attempt.pending.is_some() {
            return false;
        }
        *attempt = Attempt {
            pending: Some(Pending {
                key: options.game_key.clone(),
                name: options.game_name.clone(),
            }),
            replay,
            ..Default::default()
        };
        true
    }

    pub(super) fn finish(&self, failure: Option<Failure>) {
        let mut attempt = self.attempt();
        let pending = attempt.pending.take();
        // A start refused as busy announces nothing, so what was announced is another
        // capture, already on screen.
        let overtaken = attempt.announced;
        attempt.failure = pending
            .zip(failure.filter(|failure| {
                failure.kind != FailureKind::Canceled && !(overtaken && busy(failure))
            }))
            .map(|(pending, failure)| (pending.key, failure));
    }

    /// After a cancellation, waits for the start to notice it, so that the next view
    /// already shows the choices again.
    pub(super) fn settle(&self) {
        let deadline = Instant::now() + Duration::from_secs(1);
        while self.pending().is_some() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(25));
        }
    }

    pub(super) fn problem(&self, service: &Service, key: &str) -> Option<Problem> {
        let attempt = self.attempt();
        if let Some((_, failure)) = attempt.failure.as_ref().filter(|(game, _)| game == key) {
            return Some(Problem::Start(failure.clone()));
        }
        let status = service.manager.status();
        status
            .error
            .filter(|_| status.phase == "idle" && status.game_key.as_deref() == Some(key))
            .filter(|error| attempt.dismissed.as_ref() != Some(error))
            .map(Problem::Interrupted)
    }

    pub(super) fn dismiss(&self, service: &Service) {
        let mut attempt = self.attempt();
        attempt.failure = None;
        attempt.dismissed = service.manager.status().error;
    }

    /// Starts in the background and answers at once; the view follows by refreshing.
    pub(super) fn run(&self, service: &Service, options: CaptureOptions, replay: bool) -> bool {
        if !service.idle() || !self.begin(&options, replay) {
            return false;
        }
        let start = self.clone();
        let state = service.native.clone();
        let manager = service.manager.clone();
        let notify = service.notify();
        service.runtime.spawn_blocking(move || {
            let failure = manager.start(options, replay, notify).err();
            if matches!(&failure, Some(failure) if failure.kind == FailureKind::Recorder) {
                state.recorder_changed();
            }
            start.finish(failure);
        });
        true
    }

    #[cfg(test)]
    pub(super) fn fixture(&self, options: &CaptureOptions, outcome: Option<Failure>) {
        assert!(self.begin(options, false));
        if outcome.is_some() {
            self.finish(outcome);
        }
    }
}
