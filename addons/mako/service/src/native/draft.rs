//! What the interface remembers for each game between two requests, never written to disk.
use peligames_mako::Settings;
use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

#[derive(Clone, Default)]
pub(super) struct Draft {
    /// Settings that wait for the Lossless.dll to be saved.
    pub pending: Option<Settings>,
    /// The question before going back to the defaults is on screen.
    pub resetting: bool,
    jump: Option<&'static str>,
}

#[derive(Clone, Default)]
pub(crate) struct Drafts(Arc<Mutex<BTreeMap<String, Draft>>>);

impl Drafts {
    fn all(&self) -> MutexGuard<'_, BTreeMap<String, Draft>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(super) fn read(&self, game: &str) -> Draft {
        self.all().get(game).cloned().unwrap_or_default()
    }

    pub(super) fn update(&self, game: &str, change: impl FnOnce(&mut Draft)) {
        change(self.all().entry(game.into()).or_default());
    }

    /// Opens this tab in the next view, once.
    pub(super) fn jump(&self, game: &str, tab: &'static str) {
        self.update(game, |draft| draft.jump = Some(tab));
    }

    pub(super) fn take_jump(&self, game: &str) -> Option<&'static str> {
        self.all().get_mut(game)?.jump.take()
    }
}
