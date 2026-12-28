//! Native interface: which tabs exist, when they are locked and where each action goes.
mod advanced;
mod apply;
mod downloads;
mod draft;
mod fields;
mod game;
mod game_view;
mod management;
mod messages;
mod overview;
mod reset;
#[cfg(test)]
mod tests;
mod usage;

pub(crate) use draft::Drafts;
pub(crate) use messages::Text;

use crate::{error, Service};
use game::Game;
use peligames_addon_kit::{
    native_ui::{self as ui, Category, Control, Section, SwitchStyle, View},
    protocol::RpcError,
};
use peligames_mako::Failure;
use serde_json::Value;
use std::path::Path;

const TITLE: &str = "MAKO";
/// While something is downloaded or checked.
const REFRESH_MS: u64 = 1000;
const PROJECT: &str = "https://github.com/eugeniosegala/MAKO";

/// Errors stay as codes of the core until they leave the service, where they are translated.
type Outcome = Result<Value, String>;

pub(super) fn view(
    service: &Service,
    root: &Path,
    request: ui::Request,
) -> Result<Value, RpcError> {
    let t = Text::new(&request.context.language);
    let view = build(service, root, t, &request.context).map_err(|e| error(t.explain(&e)))?;
    ui::validate(&view).map_err(error)?;
    serde_json::to_value(view).map_err(|e| error(e.to_string()))
}

fn build(service: &Service, root: &Path, t: Text, context: &ui::Context) -> Result<View, String> {
    let game = Game::inspect(&service.drafts, root, context)?;
    if game.is_none() {
        downloads::check_if_old(service, root);
    }
    // Asked before reading the versions: what ends in between is shown by one more view.
    let running = service.activity.running();
    let mut view = View {
        title: TITLE.into(),
        ..Default::default()
    };
    if context.overview {
        view.categories
            .extend(game.and_then(|game| overview::tab(t, &game)));
        return Ok(view);
    }
    if let Some(game) = game {
        view.select_category = service.drafts.take_jump(&game.key).map(str::to_owned);
        view.categories = game_tabs(t, &game);
    }
    let management = management::tab(service, t, &context.language, root)?;
    view.categories.push(management);
    view.refresh_ms = running.then_some(REFRESH_MS);
    Ok(view)
}

fn game_tabs(t: Text, game: &Game) -> Vec<Category> {
    if game.needs_download() {
        return [
            game_view::frame(t),
            advanced::frame(t),
            usage::frame(t),
            reset::frame(t),
        ]
        .into_iter()
        .map(|tab| locked(tab, t.get("locked.download")))
        .collect();
    }
    vec![
        game_view::tab(t, game),
        if game.active() {
            advanced::tab(t, game)
        } else if game.launch.flatpak {
            locked(advanced::frame(t), t.get("blocker.flatpak_launcher"))
        } else {
            locked(advanced::frame(t), t.get("locked.enable"))
        },
        usage::tab(t),
        if game.stored {
            reset::tab(t, game)
        } else {
            locked(reset::frame(t), t.get("locked.reset"))
        },
    ]
}

pub(super) fn action(
    service: &Service,
    root: &Path,
    request: ui::Request,
) -> Result<Value, RpcError> {
    let t = Text::new(&request.context.language);
    let action = request.action.ok_or_else(|| error("Missing MAKO action"))?;
    let value = action.value.unwrap_or_default();
    route(service, root, t, &request.context, &action.id, &value).map_err(|e| error(t.explain(&e)))
}

fn route(
    service: &Service,
    root: &Path,
    t: Text,
    context: &ui::Context,
    id: &str,
    value: &str,
) -> Outcome {
    if downloads::cancel(service, id) {
        return Ok(Value::Null);
    }
    let game = Game::inspect(&service.drafts, root, context)?;
    if let Some(game) = &game {
        if reset::dismiss(service, game, id) {
            return Ok(Value::Null);
        }
    }
    service.jobs.idle().map_err(|_| Failure::Busy)?;
    if id.starts_with("runtime.") {
        return downloads::action(service, root, t, game.as_ref(), id);
    }
    let game = game.ok_or("Missing game")?;
    match id.split('.').next() {
        Some("reset") => reset::action(service, root, &game, id),
        Some("game") => game_view::action(service, root, &game, id, value),
        _ => apply::change(service, root, &game, id, value),
    }
}

fn category(id: &str, label: &str, icon: &str, hint: &str) -> Category {
    Category {
        id: id.into(),
        label: label.into(),
        icon: icon.into(),
        hint: hint.into(),
        enabled: true,
        hide_header: false,
        sections: Vec::new(),
    }
}

fn locked(mut tab: Category, reason: &str) -> Category {
    tab.enabled = false;
    tab.hint = reason.into();
    tab
}

fn section(title: &str, controls: Vec<Control>) -> Section {
    Section {
        title: title.into(),
        controls,
        columns: false,
    }
}

fn text(text: impl Into<String>) -> Control {
    Control::Text {
        label: String::new(),
        text: text.into(),
    }
}

fn row(label: impl Into<String>, hint: impl Into<String>, control: Control) -> Control {
    Control::SettingRow {
        label: label.into(),
        hint: hint.into(),
        reorder: None,
        marker: None,
        icon: String::new(),
        controls: vec![control],
    }
}

fn switch(id: &str, checked: bool, enabled: bool) -> Control {
    Control::Switch {
        appearance: SwitchStyle::Rail,
        id: id.into(),
        label: String::new(),
        hint: String::new(),
        enabled,
        checked,
        on: "true".into(),
        off: "false".into(),
    }
}

fn button(id: impl Into<String>, label: impl Into<String>) -> Control {
    Control::Button {
        id: id.into(),
        label: label.into(),
        enabled: true,
        danger: false,
        confirmation: None,
    }
}

fn removal(id: impl Into<String>, label: &str, confirmation: &str) -> Control {
    Control::Button {
        id: id.into(),
        label: label.into(),
        enabled: true,
        danger: true,
        confirmation: Some(confirmation.into()),
    }
}

fn dll_picker(t: Text, id: &str) -> Control {
    Control::FilePicker {
        id: id.into(),
        label: t.get("dll.choose").into(),
        hint: String::new(),
        extensions: vec!["dll".into()],
        directory: false,
        enabled: true,
    }
}

fn project_link(t: Text) -> Control {
    Control::Link {
        label: t.get("project").into(),
        url: PROJECT.into(),
    }
}
