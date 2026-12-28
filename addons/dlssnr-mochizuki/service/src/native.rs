//! GPUI entry point for the existing Mochizuki backend.
mod downloads;
mod game_view;
mod launch;
mod lumenite_copy;
mod management;
mod setup;
#[cfg(test)]
mod tests;

use super::{bounded, encode, error, game, runtime, RpcError, Service, Value};
use peligames_addon_kit::{
    managed::{Activity, Origin},
    native_ui::{self as ui, Category, Choice, Control, Section, View},
};
use peligames_web_origin::Web;
use serde_json::json;
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::{Arc, LazyLock, Mutex},
};

const TITLE: &str = "DLSSNR · Mochizuki";

const REFRESH_MS: u64 = 1000;

pub(super) struct State {
    origin: Arc<dyn Origin>,
    activity: Activity,
    setup: Arc<Mutex<BTreeMap<Option<String>, setup::Wizard>>>,
    games: Arc<Mutex<BTreeMap<PathBuf, game_view::Draft>>>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            origin: Arc::new(Web),
            activity: Activity::default(),
            setup: Arc::default(),
            games: Arc::default(),
        }
    }
}

type Catalog = BTreeMap<String, String>;

#[derive(Clone, Copy)]
struct Text(&'static str, &'static Catalog);

impl Text {
    fn new(language: &str) -> Self {
        fn read(source: &str) -> Catalog {
            serde_json::from_str(source).expect("bundled DLSSNR translations")
        }
        static PORTUGUESE: LazyLock<Catalog> =
            LazyLock::new(|| read(include_str!("../../ui/locales/pt-BR.json")));
        static ENGLISH: LazyLock<Catalog> =
            LazyLock::new(|| read(include_str!("../../ui/locales/en.json")));
        if language.starts_with("pt") {
            Self("pt-BR", &PORTUGUESE)
        } else {
            Self("en", &ENGLISH)
        }
    }

    fn language(&self) -> &'static str {
        self.0
    }

    fn get(&self, key: &str) -> String {
        self.1.get(key).cloned().unwrap_or_else(|| key.into())
    }
}

pub(super) fn view(
    service: &Service,
    root: &Path,
    request: ui::Request,
) -> Result<Value, RpcError> {
    let context = request.context;
    let t = Text::new(&context.language);
    if context.overview {
        let view = View {
            title: TITLE.into(),
            categories: game_view::overview(service, root, &t, &context)?
                .into_iter()
                .collect(),
            ..Default::default()
        };
        ui::validate(&view).map_err(error)?;
        return encode(view);
    }
    let mut categories = Vec::new();
    let game_scope = context.game_id.is_some() || context.directory.is_some();
    if !game_scope {
        downloads::check_if_old(service, root);
    }
    // Asked before the files are read: work that ends in between still gets one more screen.
    let working = service.native.activity.running();
    let paths = runtime::state(root).map_err(error)?;
    if game_scope {
        if setup::configured(&paths) {
            categories.extend(game_view::categories(service, root, &t, &context)?);
        } else {
            categories.extend(game_view::locked_categories(&t));
        }
    }
    let management = management::management(service, root, &t, &paths, &context)?;
    categories.push(management);
    categories.push(category(
        &t,
        "support",
        "support",
        "library-info",
        "support_hint",
        vec![Control::Link {
            label: t.get("report"),
            url: "https://github.com/pelicanux/PeliGames/issues".into(),
        }],
    ));
    let view = View {
        title: TITLE.into(),
        categories,
        refresh_ms: working.then_some(REFRESH_MS),
        ..Default::default()
    };
    ui::validate(&view).map_err(error)?;
    encode(view)
}

pub(super) fn action(
    service: &Service,
    root: PathBuf,
    request: ui::Request,
) -> Result<Value, RpcError> {
    let action = request
        .action
        .ok_or_else(|| error("Missing DLSSNR action"))?;
    let t = Text::new(&request.context.language);
    if downloads::cancel(service, &action.id) {
        return Ok(Value::Null);
    }
    if request.context.running
        && !matches!(
            action.id.as_str(),
            game_view::REMOVE_CANCEL | game_view::REMOVE_DISMISS | setup::CLOSE
        )
    {
        return Err(error(t.get("running")));
    }
    service.jobs.idle()?;
    let value = action.value.unwrap_or_default();
    if let Some(result) = setup::action(service, &root, &request.context, &t, &action.id, &value)? {
        return Ok(result);
    }
    if let Some(result) = downloads::action(service, &root, t, &action.id)? {
        return Ok(result);
    }
    match action.id.as_str() {
        "runtime.import" => {
            if value.is_empty() {
                return Err(error("Missing file selection"));
            }
            let started = service.dispatch(&action.id, root, json!({"path": value}))?;
            // How the last download ended is not about these files.
            service.native.activity.forget(downloads::ID);
            Ok(started)
        }
        lumenite_copy::REMOVE => {
            lumenite_copy::remove(&root)?;
            Ok(Value::Null)
        }
        _ => {
            if !setup::configured(&runtime::state(&root).map_err(error)?) {
                return Err(error(t.get("setup_required")));
            }
            game_view::action(service, root, request.context, &t, &action.id, value)
        }
    }
}

fn category(
    t: &Text,
    id: &str,
    key: &str,
    icon: &str,
    hint: &str,
    controls: Vec<Control>,
) -> Category {
    Category {
        id: id.into(),
        label: t.get(key),
        icon: icon.into(),
        hint: t.get(hint),
        enabled: true,
        hide_header: false,
        sections: vec![Section {
            controls,
            ..Default::default()
        }],
    }
}

fn text(label: String, text: String) -> Control {
    Control::Text { label, text }
}

fn button(t: &Text, id: &str, key: &str, enabled: bool, confirmation: Option<&str>) -> Control {
    Control::Button {
        id: id.into(),
        label: t.get(key),
        enabled,
        danger: confirmation.is_some(),
        confirmation: confirmation.map(|key| t.get(key)),
    }
}

/// A button with an icon, for what is not the main thing of the page.
fn tool_button(
    t: &Text,
    id: &str,
    key: &str,
    icon: &str,
    enabled: bool,
    confirmation: Option<&str>,
) -> Control {
    Control::LabeledButton {
        id: id.into(),
        label: t.get(key),
        icon: icon.into(),
        enabled,
        danger: false,
        quiet: id == setup::CACHE,
        stretch: false,
        confirmation: confirmation.map(|key| t.get(key)),
    }
}

fn picker(
    t: &Text,
    id: &str,
    key: &str,
    directory: bool,
    extensions: &[&str],
    enabled: bool,
) -> Control {
    Control::FilePicker {
        id: id.into(),
        label: t.get(key),
        hint: String::new(),
        extensions: extensions.iter().map(|ext| ext.to_string()).collect(),
        directory,
        enabled,
    }
}

fn choice(value: &str, label: String) -> Choice {
    Choice {
        value: value.into(),
        label,
    }
}

fn row(label: String, control: Control) -> Control {
    row_with_hint(label, String::new(), vec![control])
}

fn row_with_hint(label: String, hint: String, controls: Vec<Control>) -> Control {
    Control::SettingRow {
        label,
        hint,
        reorder: None,
        marker: None,
        icon: String::new(),
        controls,
    }
}
