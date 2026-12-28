//! A refused action answers with one sentence of the catalogs. What the core or the system
//! said about it stays behind an icon, where the action was, for the same game only.
use super::{capture_errors::tail, game::Game, row, state::PANEL_CLOSED, Text};
use crate::service::{error, Service};
use peligames_addon_kit::{
    native_ui::{Control, Section},
    protocol::RpcError,
};
use std::{
    sync::{Arc, Mutex},
    time::Instant,
};

struct Detail {
    /// Key of the game. None in the Add-on Hub, which has no game.
    game: Option<String>,
    /// Tab or page of the refused action.
    place: &'static str,
    text: String,
    seen: Instant,
}

/// Technical detail of the last refused action.
#[derive(Clone, Default)]
pub(super) struct Refusal(Arc<Mutex<Option<Detail>>>);

impl Refusal {
    pub(super) fn note(&self, game: Option<String>, place: &'static str, detail: impl ToString) {
        *self.0.lock().unwrap() = Some(Detail {
            game,
            place,
            text: tail(&detail.to_string()),
            seen: Instant::now(),
        });
    }

    /// The person moved on to another action.
    pub(super) fn forget(&self) {
        *self.0.lock().unwrap() = None;
    }

    /// Called by each view: the detail ends with a visit to another game, or with a panel
    /// closed for a while.
    pub(super) fn arrive(&self, game: Option<&Game>) {
        let mut refusal = self.0.lock().unwrap();
        let game = game.map(|game| &game.key);
        if let Some(detail) = refusal.as_mut() {
            if detail.game.as_ref() == game && detail.seen.elapsed() < PANEL_CLOSED {
                detail.seen = Instant::now();
            } else {
                *refusal = None;
            }
        }
    }

    pub(super) fn show(&self, t: &Text, place: &str, sections: &mut [Section]) {
        let refusal = self.0.lock().unwrap();
        let detail = refusal
            .as_ref()
            .filter(|detail| detail.place == place && !detail.text.is_empty());
        if let Some((detail, section)) = detail.zip(sections.last_mut()) {
            section.controls.push(row(
                t.get("technical_detail"),
                String::new(),
                vec![Control::Info {
                    id: format!("{place}.technical-detail"),
                    text: detail.text.clone(),
                }],
            ));
        }
    }

    /// The panel was closed long ago.
    #[cfg(test)]
    pub(super) fn leave(&self) {
        if let Some(detail) = self.0.lock().unwrap().as_mut() {
            detail.seen = Instant::now().checked_sub(PANEL_CLOSED).unwrap();
        }
    }
}

pub(super) fn refuse(
    service: &Service,
    t: &Text,
    game: Option<&Game>,
    place: &'static str,
    key: &str,
    detail: impl ToString,
) -> RpcError {
    let game = game.map(|game| game.key.clone());
    service.native.refusal.note(game, place, detail);
    error(t.get(key))
}
