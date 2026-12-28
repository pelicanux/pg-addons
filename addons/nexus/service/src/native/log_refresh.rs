//! Periodic refresh of an open log. Only the log itself is read again: plugins,
//! saves, backups and checks behind the dialog cannot change on their own.
use super::{api::GameView, dialogs, Service, Subpage, UiText};
use crate::tauri_shim;
use peligames_addon_kit::native_ui::{Category, Context, View};
use std::path::PathBuf;

pub(crate) struct Cached {
    /// The same service also answers the settings page and other games.
    place: (Option<PathBuf>, Option<String>),
    game: GameView,
    categories: Vec<Category>,
}

fn place(context: &Context) -> (Option<PathBuf>, Option<String>) {
    (context.directory.clone(), context.game_id.clone())
}

impl Service {
    /// Keeps the page behind the log, unless something in it is still changing.
    pub(super) fn cache_log_view(
        &mut self,
        context: &Context,
        game: &GameView,
        categories: &[Category],
        refresh_ms: Option<u64>,
    ) {
        self.state.cached_log_view = (refresh_ms.is_none() && self.state.install_sequence.is_none())
            .then(|| Cached { place: place(context), game: game.clone(), categories: categories.to_vec() });
    }

    pub(super) fn refreshed_log_view(&mut self, t: &UiText, context: &Context) -> Option<View> {
        let state = &mut self.state;
        let Some(Subpage::Logs { tab, limit_lines }) = &state.subpage else {
            state.cached_log_view = None;
            return None;
        };
        let cached = state.cached_log_view.as_ref().filter(|cached| {
            cached.place == place(context) && state.active_game_id.as_deref() == Some(cached.game.id.as_str())
        })?;
        // A download started from the site asks for its own page.
        if state.pending_select_category.is_none() {
            state.pending_select_category = tauri_shim::take_category_redirect(&cached.game.id);
        }
        if state.pending_select_category.is_some()
            || state.error.is_some()
            || state.note.is_some()
            || tauri_shim::last_error().is_some()
            || tauri_shim::collection_requested()
        {
            return None;
        }
        let content = dialogs::logs::load_content(&self.rt, &cached.game.id, tab, t);
        Some(View {
            title: "Nexus Mods".into(),
            categories: cached.categories.clone(),
            select_category: None,
            subpage: Some(dialogs::logs::subpage(t, &cached.game, tab, *limit_lines, &content)),
            notice: None,
            refresh_ms: Some(tab.refresh_ms()),
        })
    }
}
