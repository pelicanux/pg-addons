//! What the pages of each game remember while the service runs.
use super::Game;
use crate::{game::Installation, install::LOADERS};
use peligames_addon_kit::native_ui::Context;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default)]
pub(crate) struct Pages(BTreeMap<String, Memory>);

#[derive(Clone, Default)]
pub(super) struct Memory {
    /// Cards that the person opened or closed.
    toggled: BTreeSet<String>,
    /// Installation options, kept until the installation.
    pub(super) full: Option<bool>,
    pub(super) loader: Option<&'static str>,
    once: Once,
}

/// Shown by the next view only.
#[derive(Clone, Default)]
pub(super) struct Once {
    pub(super) notice: Option<&'static str>,
    pub(super) category: Option<&'static str>,
}

impl Pages {
    pub(super) fn of(&mut self, context: &Context) -> &mut Memory {
        let folder = || Some(context.directory.as_ref()?.to_string_lossy().into_owned());
        let game = context.game_id.clone().or_else(folder);
        self.0.entry(game.unwrap_or_default()).or_default()
    }

    pub(super) fn show(&mut self, context: &Context) -> (Memory, Once) {
        let memory = self.of(context);
        let once = std::mem::take(&mut memory.once);
        (memory.clone(), once)
    }
}

impl Memory {
    pub(super) fn tell(&mut self, notice: &'static str) {
        self.once.notice = Some(notice);
    }

    pub(super) fn open(&mut self, category: &'static str) {
        self.once.category = Some(category);
    }

    pub(super) fn toggle(&mut self, card: &str) {
        if !self.toggled.remove(card) {
            self.toggled.insert(card.into());
        }
    }

    pub(super) fn is_open(&self, card: &str, by_default: bool) -> bool {
        self.toggled.contains(card) != by_default
    }

    pub(super) fn installed(&mut self) {
        *self = Self::default();
        self.tell("installed");
    }

    /// ANR joins the OptiScaler of the game; without one, the package brings it.
    pub(super) fn target(&self, game: &Game) -> Installation {
        if game.has_optiscaler() && !self.full.unwrap_or(false) {
            return Installation::Addon;
        }
        Installation::Full {
            loader: self.loader.unwrap_or(LOADERS[0]).into(),
        }
    }
}
