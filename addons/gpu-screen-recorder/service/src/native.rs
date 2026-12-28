//! Screens of the recorder, described for the launcher to draw.
mod capture;
mod capture_errors;
mod clips;
mod downloads;
mod game;
mod general;
mod library;
mod management;
mod more;
mod more_actions;
mod presets;
mod probe;
mod refusal;
mod start;
mod state;
#[cfg(test)]
mod tests;
mod text;

pub(crate) use state::State;

use crate::service::{error, Service};
use game::Game;
use peligames_addon_kit::{
    native_ui::{self as ui, Category, Choice, Control, Section, SwitchStyle, View},
    protocol::RpcError,
};
use peligames_gpu_screen_recorder::capture::CaptureStatus;
use serde_json::Value;
use text::Text;

const TITLE: &str = "GPU Screen Recorder";
const PROJECT: &str = "https://git.dec05eba.com/gpu-screen-recorder/";
const BUSY_REFRESH_MS: u64 = 1000;
const IDLE_REFRESH_MS: u64 = 3000;

/// What every tab reads: one look at the recorder and at the capture in progress.
struct Screen<'a> {
    service: &'a Service,
    t: &'a Text,
    game: Option<&'a Game>,
    status: CaptureStatus,
    recorder: management::Recorder,
}

impl<'a> Screen<'a> {
    fn new(service: &'a Service, t: &'a Text, game: Option<&'a Game>) -> Self {
        Self {
            service,
            t,
            game,
            status: service.manager.status(),
            recorder: management::Recorder::find(service),
        }
    }

    /// A capture is running or about to run, in any game.
    fn capturing(&self) -> bool {
        self.status.phase != "idle" || self.service.native.start.pending().is_some()
    }
}

pub(crate) fn handle(service: &Service, method: &str, request: Value) -> Result<Value, RpcError> {
    let request: ui::Request = serde_json::from_value(request).map_err(error)?;
    let t = Text::new(&request.context.language);
    let game = Game::from_context(&request.context);
    if method == "native.view" {
        let view = view(service, &t, game.as_ref());
        ui::validate(&view).map_err(error)?;
        return serde_json::to_value(view).map_err(error);
    }
    let action = request
        .action
        .ok_or_else(|| error("Missing recorder action"))?;
    let value = action.value.unwrap_or_default();
    self::action(service, &t, game.as_ref(), &action.id, value)
}

fn view(service: &Service, t: &Text, game: Option<&Game>) -> View {
    if let Some(game) = game {
        game.sync(service);
        service.native.arrive(game);
    }
    service.native.refusal.arrive(game);
    // Asked before looking at the recorder: what ends in between is shown by one more view.
    let working = service.native.activity.running();
    let screen = Screen::new(service, t, game);
    let management = management::category(&screen);
    let general = general::category(&screen);
    let usage = usage(t);
    let mut categories = match game {
        Some(game) if screen.recorder.ready() => {
            vec![
                capture::category(&screen, game),
                library::category(&screen, game),
                general,
                usage,
                management,
            ]
        }
        // The launcher opens the first available tab, so the missing step comes first.
        Some(game) => vec![
            management,
            capture::locked(t),
            library::category(&screen, game),
            general,
            usage,
        ],
        None => vec![management, general, usage],
    };
    for category in categories.iter_mut().filter(|category| category.enabled) {
        let refusal = &service.native.refusal;
        refusal.show(t, &category.id, &mut category.sections);
    }
    let subpage = game
        .filter(|_| screen.recorder.ready())
        .and_then(|game| Some((game, service.native.place(game).more?)))
        // Its settings are locked during a capture, which may start from inside the game.
        .and_then(|(game, level)| {
            if screen.capturing() {
                service.native.go(game, |place| place.more = None);
                return None;
            }
            Some(more::page(&screen, game, level))
        });
    let refresh = if screen.capturing() || working || service.native.clips.reading() {
        BUSY_REFRESH_MS
    } else {
        IDLE_REFRESH_MS
    };
    View {
        title: TITLE.into(),
        categories,
        refresh_ms: Some(refresh),
        subpage,
        select_category: game
            .filter(|game| screen.recorder.ready() && service.native.take_download(&game.key))
            .map(|_| capture::ID.into()),
        ..Default::default()
    }
}

fn action(
    service: &Service,
    t: &Text,
    game: Option<&Game>,
    id: &str,
    value: String,
) -> Result<Value, RpcError> {
    service.native.refusal.forget();
    let domain = id.split('.').next().unwrap_or_default();
    match (domain, game) {
        ("runtime", _) => downloads::action(service, *t, game, id),
        ("general", _) => general::action(service, t, game, id, value),
        ("more", Some(game)) => more_actions::action(service, t, game, id, &value),
        ("library", Some(game)) => library::action(service, t, game, id, &value),
        ("capture", Some(game)) => capture::action(service, t, game, id, &value),
        _ => Err(error("Unknown recorder action")),
    }
}

/// One download, removal or capture action at a time, even with two panels open.
fn available(service: &Service, t: &Text) -> Result<(), RpcError> {
    let idle = service.jobs.idle();
    idle.map_err(|_| error(t.get("operation_running")))
}

fn usage(t: &Text) -> Category {
    category(
        t,
        "usage",
        "library-info",
        "usage_hint",
        vec![link(t, "project_link", PROJECT)],
    )
}

fn category(t: &Text, id: &str, icon: &str, hint: &str, controls: Vec<Control>) -> Category {
    Category {
        id: id.into(),
        label: t.get(&format!("tab_{id}")),
        icon: icon.into(),
        hint: if hint.is_empty() {
            String::new()
        } else {
            t.get(hint)
        },
        enabled: true,
        hide_header: false,
        sections: vec![Section {
            controls,
            ..Default::default()
        }],
    }
}

fn button(t: &Text, id: &str, key: &str) -> Control {
    Control::Button {
        id: id.into(),
        label: t.get(key),
        enabled: true,
        danger: false,
        confirmation: None,
    }
}

fn row(label: String, hint: String, controls: Vec<Control>) -> Control {
    Control::SettingRow {
        label,
        hint,
        reorder: None,
        marker: None,
        icon: String::new(),
        controls,
    }
}

fn note(t: &Text, key: &str) -> Control {
    Control::AccentNote {
        icon: "library-info".into(),
        text: t.get(key),
    }
}

fn link(t: &Text, key: &str, url: &str) -> Control {
    Control::Link {
        label: t.get(key),
        url: url.into(),
    }
}

fn choice(value: &str, label: String) -> Choice {
    Choice {
        value: value.into(),
        label,
    }
}

fn switch(id: &str, checked: bool) -> Control {
    Control::Switch {
        appearance: SwitchStyle::Rail,
        id: id.into(),
        label: String::new(),
        hint: String::new(),
        enabled: true,
        checked,
        // Values sent back to the service, not text on screen.
        on: "true".into(),
        off: "false".into(),
    }
}
