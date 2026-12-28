//! Pages of one game: whether AFMF is on, its options and how to use it.
mod blockers;
mod options;
#[cfg(test)]
mod tests;
mod usage;

use super::{button, category, error, launch, note, row, section, RpcError, Text, OPEN_MANAGEMENT};
use blockers::Blocker;
use peligames_addon_kit::native_ui::{Category, Context, Control, Launch, SwitchStyle};
use peligames_afmf::Settings;

pub(super) const ID: &str = "game";
const ENABLED: &str = "game.enabled";

pub(super) struct Game<'a> {
    launch: Option<&'a Launch>,
    pub(super) settings: Settings,
    ready: bool,
    running: bool,
    blocker: Option<Blocker>,
}

impl<'a> Game<'a> {
    pub(super) fn new(context: &'a Context, ready: bool) -> Self {
        Self::inspect(context, ready, launch::monitoring_ready)
    }

    fn inspect(context: &'a Context, ready: bool, monitoring_ready: impl FnOnce() -> bool) -> Self {
        let launch = context.launch.as_ref();
        Self {
            launch,
            ready,
            running: context.running,
            blocker: blockers::find(launch, context.running, ready, monitoring_ready),
            settings: launch::settings(launch),
        }
    }

    /// Whether the launcher would accept a change now.
    fn editable(&self) -> bool {
        !self.running && self.launch.is_some_and(|launch| launch.supported)
    }
}

pub(super) fn categories(t: Text, game: &Game) -> Vec<Category> {
    let mut pages = [
        category(ID, t.get("tab_game"), "settings", "", Vec::new()),
        category(
            "settings",
            t.get("tab_options"),
            "sliders",
            t.get("tab_options_hint"),
            Vec::new(),
        ),
        category(
            "usage",
            t.get("tab_usage"),
            "library-info",
            t.get("tab_usage_hint"),
            Vec::new(),
        ),
    ];
    // A game that is on without the component keeps its page, to be turned off.
    let open = [game.ready || game.settings.enabled, game.ready, game.ready];
    for (page, open) in pages.iter_mut().zip(open) {
        page.enabled = open;
        if !open {
            page.hint = t.get("download_first").into();
        }
    }
    let [main, options, usage] = &mut pages;
    if main.enabled {
        main.hide_header = true;
        main.sections = vec![section("", activation(t, game))];
    }
    if options.enabled {
        options.sections = options::sections(t, game);
        usage.sections = vec![section("", usage::controls(t, game))];
    }
    pages.into()
}

/// The state and the switch. A blocker takes the place of a switch that cannot be turned on.
fn activation(t: Text, game: &Game) -> Vec<Control> {
    let on = game.settings.enabled;
    let detail = match (game.blocker, on) {
        (Some(_), _) => "",
        (None, true) => t.get("next_open"),
        (None, false) => t.get("ready_detail"),
    };
    let mut controls = vec![Control::StatusStrip {
        badge: t.get(if on { "on" } else { "off" }).into(),
        detail: detail.into(),
        success: on,
        actions: Vec::new(),
    }];
    if let Some(blocker) = game.blocker {
        controls.push(blocker.card(t, on));
    }
    let replaced = !on && !matches!(game.blocker, None | Some(Blocker::Running));
    if game.launch.is_some() && !replaced {
        controls.push(row(
            t.get("enable"),
            t.get("enable_hint"),
            switch(ENABLED, on, game.editable()),
        ));
    }
    if game.blocker.is_none() {
        controls.extend(
            game.launch
                .and_then(|launch| blockers::advice(launch, on))
                .map(|key| note(t.get(key))),
        );
    }
    controls
}

/// The settings after an action, and what to tell once the launcher has them.
pub(super) struct Change {
    pub(super) settings: Settings,
    pub(super) notice: Option<String>,
}

pub(super) fn action(t: Text, game: &Game, id: &str, value: &str) -> Result<Change, RpcError> {
    if game.launch.is_none() {
        return Err(error(t.get("blocked_old_launcher")));
    }
    let mut next = game.settings.clone();
    let mut notice = None;
    if id == ENABLED {
        next.enabled = flag(t, value)?;
        if let Some(blocker) = game
            .blocker
            .filter(|_| next.enabled && !game.settings.enabled)
        {
            return Err(error(blocker.refusal(t)));
        }
    } else if id.starts_with(options::PREFIX) {
        notice = options::change(t, &mut next, id, value)?;
        if notice.is_none() && next != game.settings {
            notice = Some(t.get("saved").into());
        }
    } else {
        return Err(error("Unknown AFMF action"));
    }
    next.validate().map_err(|_| error(t.get("error_option")))?;
    Ok(Change {
        settings: next,
        notice,
    })
}

fn switch(id: &str, checked: bool, enabled: bool) -> Control {
    Control::Switch {
        appearance: SwitchStyle::Rail,
        id: id.into(),
        label: String::new(),
        hint: String::new(),
        enabled,
        checked,
        on: "on".into(),
        off: "off".into(),
    }
}

fn flag(t: Text, value: &str) -> Result<bool, RpcError> {
    match value {
        "on" => Ok(true),
        "off" => Ok(false),
        _ => Err(error(t.get("error_option"))),
    }
}
