//! What the screens remember between two views.
use super::{clips::Clips, game::Game, more::Level, probe::Probe, refusal::Refusal, start::Start};
use peligames_addon_kit::managed::Activity;
use peligames_gpu_screen_recorder::{
    capture::{
        self,
        selection::{AudioSources, EncoderSupport},
        CaptureSupport,
    },
    capture_runtime::{self, RuntimeStatus},
};
use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

const RECORDER_AGE: Duration = Duration::from_secs(30);
const ENCODERS_AGE: Duration = Duration::from_secs(600);
const AUDIO_AGE: Duration = Duration::from_secs(5);
/// Longer than any wait between two views of an open panel.
pub(super) const PANEL_CLOSED: Duration = Duration::from_secs(20);

/// Where the person is inside the screens of one game.
#[derive(Clone, Default)]
pub(super) struct Place {
    /// Page "More settings", when open.
    pub(super) more: Option<Level>,
    /// Page of the videos tab, from zero.
    pub(super) page: usize,
    /// Video whose details are open.
    pub(super) clip: Option<String>,
}

struct Visit {
    game: String,
    seen: Instant,
    place: Place,
}

#[derive(Clone, Default)]
pub(crate) struct State {
    pub(super) support: Probe<CaptureSupport>,
    pub(super) runtime: Probe<RuntimeStatus>,
    pub(super) activity: Activity,
    pub(crate) start: Start,
    pub(super) clips: Clips,
    pub(super) refusal: Refusal,
    /// Game whose recorder download just ended; its next view opens the capture tab.
    downloaded: Arc<Mutex<Option<String>>>,
    pub(super) encoders: Probe<EncoderSupport>,
    pub(super) audio: Probe<AudioSources>,
    visit: Arc<Mutex<Option<Visit>>>,
}

impl State {
    pub(super) fn support(&self) -> Option<Result<CaptureSupport, String>> {
        self.support.read(RECORDER_AGE, capture::support)
    }

    pub(super) fn runtime(&self) -> Option<RuntimeStatus> {
        self.runtime
            .read(RECORDER_AGE, capture_runtime::status)
            .and_then(Result::ok)
    }

    pub(super) fn encoders(&self) -> Option<EncoderSupport> {
        self.encoders
            .read(ENCODERS_AGE, capture::encoder_support)
            .and_then(Result::ok)
    }

    pub(super) fn audio(&self) -> Option<AudioSources> {
        self.audio
            .read(AUDIO_AGE, capture::audio_sources)
            .and_then(Result::ok)
    }

    /// Called by each view. Another game, or a panel closed for a while, starts from the
    /// first screen.
    pub(super) fn arrive(&self, game: &Game) {
        let mut visit = self.visit.lock().unwrap();
        match visit.as_mut().filter(|visit| visit.game == game.key) {
            Some(visit) if visit.seen.elapsed() < PANEL_CLOSED => visit.seen = Instant::now(),
            _ => {
                *visit = Some(Visit {
                    game: game.key.clone(),
                    seen: Instant::now(),
                    place: Place::default(),
                })
            }
        }
    }

    pub(super) fn place(&self, game: &Game) -> Place {
        let visit = self.visit.lock().unwrap();
        visit
            .as_ref()
            .filter(|visit| visit.game == game.key)
            .map(|visit| visit.place.clone())
            .unwrap_or_default()
    }

    pub(super) fn go(&self, game: &Game, change: impl FnOnce(&mut Place)) {
        let mut visit = self.visit.lock().unwrap();
        if let Some(visit) = visit.as_mut().filter(|visit| visit.game == game.key) {
            change(&mut visit.place);
        }
    }

    /// The panel was closed long ago.
    #[cfg(test)]
    pub(super) fn leave(&self) {
        if let Some(visit) = self.visit.lock().unwrap().as_mut() {
            visit.seen = Instant::now().checked_sub(PANEL_CLOSED).unwrap();
        }
        self.refusal.leave();
    }

    pub(super) fn recorder_changed(&self) {
        self.support.forget();
        self.runtime.forget();
        self.encoders.forget();
        self.audio.forget();
    }

    pub(super) fn announce_download(&self, game: Option<String>) {
        *self.downloaded.lock().unwrap() = game;
    }

    pub(super) fn take_download(&self, game: &str) -> bool {
        let mut downloaded = self.downloaded.lock().unwrap();
        let matches = downloaded.as_deref() == Some(game);
        if matches {
            *downloaded = None;
        }
        matches
    }
}
