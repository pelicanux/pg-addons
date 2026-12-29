//! How fast a download goes, as the average of its last seconds.
use std::{collections::VecDeque, time::{Duration, Instant}};

const WINDOW: Duration = Duration::from_secs(3);
/// Less than this says little about the speed.
const SHORTEST: Duration = Duration::from_millis(500);

#[derive(Default)]
pub(super) struct Meter(VecDeque<(Instant, u64)>);

impl Meter {
    /// Bytes per second after `received` bytes at `now`.
    pub(super) fn record(&mut self, received: u64, now: Instant) -> Option<u64> {
        self.0.push_back((now, received));
        while self.0.len() > 2 && now.duration_since(self.0[1].0) >= WINDOW { self.0.pop_front(); }
        let (since, before) = self.0[0];
        let elapsed = now.duration_since(since);
        (elapsed >= SHORTEST).then(|| (received.saturating_sub(before) as f64 / elapsed.as_secs_f64()) as u64)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn follows_the_last_seconds() {
        let start = Instant::now();
        let mut meter = Meter::default();
        assert_eq!(meter.record(0, start), None);
        assert_eq!(meter.record(1_000, start + Duration::from_secs(1)), Some(1_000));
        for second in 2..=6 { meter.record(1_000, start + Duration::from_secs(second)); }
        assert_eq!(meter.record(1_000, start + Duration::from_secs(7)), Some(0));
    }
}
