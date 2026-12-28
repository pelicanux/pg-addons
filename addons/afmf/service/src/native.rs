//! Native screens of the AFMF integration, described to the launcher.
mod downloads;
mod errors;
mod game_view;
mod launch;
mod management;
#[cfg(test)]
mod tests;

use super::{error, RpcError, Service, Value};
use peligames_addon_kit::{
    managed::Activity,
    native_ui::{self as ui, Category, Context, Control, Section, View},
};
use peligames_afmf::management as component;
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::{Arc, LazyLock, Mutex},
};

/// Opens the component page from a game page.
const OPEN_MANAGEMENT: &str = "game.manage";
/// While something is downloaded or checked.
const REFRESH_MS: u64 = 1000;

#[derive(Clone, Default)]
pub(super) struct State {
    activity: Activity,
    pending: Arc<Mutex<BTreeMap<String, Pending>>>,
}

/// What the next view of a game shows once.
#[derive(Default)]
struct Pending {
    category: Option<&'static str>,
    change: Option<game_view::Change>,
}

impl State {
    fn next_view(&self, context: &Context, change: impl FnOnce(&mut Pending)) {
        if let Some(game) = &context.game_id {
            let mut pending = self.pending.lock().unwrap_or_else(|e| e.into_inner());
            change(pending.entry(game.clone()).or_default());
        }
    }

    fn take(&self, game: &str) -> Pending {
        let mut pending = self.pending.lock().unwrap_or_else(|e| e.into_inner());
        pending.remove(game).unwrap_or_default()
    }
}

/// One of the bundled translations.
#[derive(Clone, Copy)]
struct Text(&'static BTreeMap<String, String>);

impl Text {
    fn new(language: &str) -> Self {
        fn catalog(source: &str) -> BTreeMap<String, String> {
            serde_json::from_str(source).expect("bundled AFMF translations")
        }
        static PORTUGUESE: LazyLock<BTreeMap<String, String>> =
            LazyLock::new(|| catalog(include_str!("../../ui/locales/pt-BR.json")));
        static ENGLISH: LazyLock<BTreeMap<String, String>> =
            LazyLock::new(|| catalog(include_str!("../../ui/locales/en.json")));
        Self(if language.starts_with("pt") {
            &PORTUGUESE
        } else {
            &ENGLISH
        })
    }

    fn get(self, key: &'static str) -> &'static str {
        debug_assert!(self.0.contains_key(key), "missing AFMF text: {key}");
        self.0.get(key).map_or(key, String::as_str)
    }

    /// The text of `key` with `{name}` replaced by `value`.
    fn with(self, key: &'static str, name: &str, value: &str) -> String {
        self.get(key).replace(&format!("{{{name}}}"), value)
    }
}

pub(super) fn view(
    service: &Service,
    root: &Path,
    request: ui::Request,
) -> Result<Value, RpcError> {
    let context = request.context;
    let t = Text::new(&context.language);
    if context.game_id.is_none() {
        downloads::check_if_old(service, root);
    }
    // Asked before reading the state: what ends in between is shown by one more view.
    let running = service.native.activity.running();
    let state = component::state(root).map_err(|e| errors::explain(t, "error_files", &e))?;
    let mut view = View {
        title: t.get("title").into(),
        ..Default::default()
    };
    if let Some(id) = &context.game_id {
        let game = game_view::Game::new(&context, state.ready);
        let pending = service.native.take(id);
        view.select_category = pending.category.map(Into::into);
        // The launcher may have refused the change; only a saved one is confirmed.
        view.notice = pending
            .change
            .filter(|change| change.settings == game.settings)
            .and_then(|change| change.notice);
        view.categories = game_view::categories(t, &game);
    }
    view.categories
        .push(management::page(service, root, t, &state, &context));
    view.refresh_ms = running.then_some(REFRESH_MS);
    ui::validate(&view).map_err(error)?;
    serde_json::to_value(view).map_err(|e| error(e.to_string()))
}

pub(super) fn action(
    service: &Service,
    root: PathBuf,
    request: ui::Request,
) -> Result<Value, RpcError> {
    let action = request.action.ok_or_else(|| error("Missing AFMF action"))?;
    let context = request.context;
    let t = Text::new(&context.language);
    if action.id == OPEN_MANAGEMENT {
        service
            .native
            .next_view(&context, |next| next.category = Some(management::ID));
        return Ok(Value::Null);
    }
    if context.running && !downloads::stops(&action.id) {
        return Err(error(t.get("blocked_running")));
    }
    if action.id.starts_with("runtime.") {
        return downloads::action(service, root, &context, t, &action.id);
    }
    let state = component::state(&root).map_err(|e| errors::explain(t, "error_files", &e))?;
    let game = game_view::Game::new(&context, state.ready);
    let value = action.value.unwrap_or_default();
    let change = game_view::action(t, &game, &action.id, &value)?;
    let answer = if change.settings == game.settings {
        Value::Null
    } else {
        launch::select(&change.settings)?
    };
    service
        .native
        .next_view(&context, |next| next.change = Some(change));
    Ok(answer)
}

fn category(id: &str, label: &str, icon: &str, hint: &str, sections: Vec<Section>) -> Category {
    Category {
        id: id.into(),
        label: label.into(),
        icon: icon.into(),
        hint: hint.into(),
        enabled: true,
        hide_header: false,
        sections,
    }
}

fn section(title: &str, controls: Vec<Control>) -> Section {
    Section {
        title: title.into(),
        controls,
        ..Default::default()
    }
}

fn row(label: impl Into<String>, hint: &str, control: Control) -> Control {
    Control::SettingRow {
        label: label.into(),
        hint: hint.into(),
        reorder: None,
        marker: None,
        icon: String::new(),
        controls: vec![control],
    }
}

fn button(id: impl Into<String>, label: &str, enabled: bool) -> Control {
    Control::Button {
        id: id.into(),
        label: label.into(),
        enabled,
        danger: false,
        confirmation: None,
    }
}

fn note(text: impl Into<String>) -> Control {
    Control::AccentNote {
        icon: "library-info".into(),
        text: text.into(),
    }
}

fn paragraph(text: impl Into<String>) -> Control {
    Control::Text {
        label: String::new(),
        text: text.into(),
    }
}
