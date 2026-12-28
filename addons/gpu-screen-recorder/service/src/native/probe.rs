//! Slow questions to the recorder, answered in the background and kept for a while.
use std::{
    sync::{Arc, Condvar, Mutex, MutexGuard},
    time::{Duration, Instant},
};

/// A view waits this long for the first answer; later ones arrive on a refresh.
const FIRST_ANSWER: Duration = Duration::from_secs(4);
const RETRY: Duration = Duration::from_secs(10);

struct Slot<T> {
    answer: Option<Result<T, String>>,
    read_at: Option<Instant>,
    loading: bool,
    generation: u64,
}

pub(super) struct Probe<T>(Arc<(Mutex<Slot<T>>, Condvar)>);

impl<T> Default for Probe<T> {
    fn default() -> Self {
        let slot = Slot {
            answer: None,
            read_at: None,
            loading: false,
            generation: 0,
        };
        Self(Arc::new((Mutex::new(slot), Condvar::new())))
    }
}

impl<T> Clone for Probe<T> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<T: Clone + Send + 'static> Probe<T> {
    fn slot(&self) -> MutexGuard<'_, Slot<T>> {
        self.0 .0.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub(super) fn read(
        &self,
        max_age: Duration,
        load: impl FnOnce() -> Result<T, String> + Send + 'static,
    ) -> Option<Result<T, String>> {
        let mut slot = self.slot();
        let max_age = match slot.answer {
            Some(Err(_)) => RETRY.min(max_age),
            _ => max_age,
        };
        if !slot.loading && slot.read_at.is_none_or(|at| at.elapsed() > max_age) {
            slot.loading = true;
            let generation = slot.generation;
            let probe = self.clone();
            std::thread::spawn(move || {
                let answer = load();
                let mut slot = probe.slot();
                slot.loading = false;
                if slot.generation == generation {
                    slot.answer = Some(answer);
                    slot.read_at = Some(Instant::now());
                }
                probe.0 .1.notify_all();
            });
        }
        if slot.answer.is_none() {
            slot = self
                .0
                 .1
                .wait_timeout_while(slot, FIRST_ANSWER, |slot| {
                    slot.answer.is_none() && slot.loading
                })
                .unwrap_or_else(|e| e.into_inner())
                .0;
        }
        slot.answer.clone()
    }

    /// The recorder changed: an answer still being read is outdated too.
    pub(super) fn forget(&self) {
        let mut slot = self.slot();
        slot.generation += 1;
        slot.answer = None;
        slot.read_at = None;
    }

    /// An answer that never gets old, so that a test does not run the real question.
    #[cfg(test)]
    pub(super) fn answer(&self, answer: Result<T, String>) {
        let mut slot = self.slot();
        slot.answer = Some(answer);
        slot.read_at = Some(Instant::now() + Duration::from_secs(24 * 3600));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LONG: Duration = Duration::from_secs(600);

    #[test]
    fn an_answer_is_reused_until_the_recorder_changes() {
        let probe = Probe::default();
        assert_eq!(probe.read(LONG, || Ok(1)), Some(Ok(1)));
        assert_eq!(probe.read(LONG, || Ok(2)), Some(Ok(1)));
        probe.forget();
        assert_eq!(probe.read(LONG, || Ok(3)), Some(Ok(3)));
    }

    #[test]
    fn a_stale_answer_stays_on_screen_while_the_next_one_is_read() {
        let probe = Probe::default();
        probe.read(LONG, || Ok(1));
        let (send, receive) = std::sync::mpsc::channel::<()>();
        let slow = move || {
            let _ = receive.recv();
            Ok(2)
        };
        assert_eq!(probe.read(Duration::ZERO, slow), Some(Ok(1)));
        send.send(()).unwrap();
        while probe.slot().loading {
            std::thread::yield_now();
        }
        assert_eq!(probe.read(LONG, || Ok(3)), Some(Ok(2)));
    }

    #[test]
    fn an_answer_read_before_a_change_is_discarded() {
        let probe = Probe::default();
        probe.read(LONG, || Ok(1));
        let (send, receive) = std::sync::mpsc::channel::<()>();
        probe.read(Duration::ZERO, move || {
            let _ = receive.recv();
            Ok(2)
        });
        probe.forget();
        send.send(()).unwrap();
        while probe.slot().loading {
            std::thread::yield_now();
        }
        assert_eq!(probe.read(LONG, || Ok(3)), Some(Ok(3)));
    }
}
