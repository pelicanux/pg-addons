//! "This game": one sentence with the state and the single thing to do next.
use super::{
    Failure, Screen,
    controls::{button, card, danger, note, paragraph, row, section, status, switch},
    downloads::needed,
};
use crate::{
    component::Package,
    game::{ANR, Game, Installation, RECORDER},
    install::{self, LOADERS},
};
use peligames_addon_kit::native_ui::{
    Choice, Control, RadioChoice, Section, StatusItem, StatusTone,
};

pub(super) const ID: &str = "game";
pub(super) const DOWNLOAD: &str = "game.download.primary";
pub(super) const INSTALL: &str = "game.install.primary";
pub(super) const MODE: &str = "game.mode";
pub(super) const LOADER: &str = "game.loader";
pub(super) const UPDATE: &str = "game.update";
pub(super) const REMOVE: &str = "game.remove";
pub(super) const ENABLED: &str = "game.enabled";
pub(super) const USE_ANR: &str = "game.provider.primary";
pub(super) const MENU_ON: &str = "game.menu.primary";

/// Values of `MODE`.
pub(super) const FULL: &str = "full";
const ADDON: &str = "addon";

pub(super) fn sections(screen: &Screen) -> Vec<Section> {
    let controls = match &screen.game {
        Err(Failure::LinuxGame) => vec![blocked(screen, "linux_title", "linux_text")],
        Err(_) => vec![blocked(screen, "folder_title", "folder_text")],
        Ok(game) => match &game.installation {
            Some(installation) => installed(screen, game, installation),
            None if screen.running => vec![running(screen)],
            None if !Package::Anr.ready(screen.root) => {
                let texts = ["missing", "missing_hint"];
                vec![needed(screen, Package::Anr, DOWNLOAD, texts)]
            }
            None => ready(screen, game),
        },
    };
    vec![section(controls)]
}

fn blocked(screen: &Screen, title: &'static str, text: &'static str) -> Control {
    let t = screen.t;
    let icon = "runner-warning";
    card(icon, StatusTone::Muted, t.get(title), t.get(text), None)
}

pub(super) fn running(screen: &Screen) -> Control {
    blocked(screen, "running_title", "running")
}

fn ready(screen: &Screen, game: &Game) -> Vec<Control> {
    let t = screen.t;
    let target = screen.memory.target(game);
    let full = matches!(target, Installation::Full { .. });
    let replaces = full && install::replaces(&game.directory);
    let text = match (full, replaces) {
        (false, _) => "ready_addon",
        (true, false) => "ready_full",
        (true, true) => "ready_replace",
    };
    let install = if replaces {
        danger(INSTALL, t.get("install"), true, t.get("replace_confirm"))
    } else {
        button(INSTALL, t.get("install"), true)
    };
    let mut controls = vec![card(
        "check",
        StatusTone::Accent,
        t.get("ready"),
        t.get(text),
        Some(install),
    )];
    let open = screen.memory.is_open("install", false);
    controls.push(screen.expandable(
        "install",
        t.get("install_options"),
        t.get("install_options_hint"),
        open,
        || install_options(screen, game, &target),
    ));
    if open {
        controls.push(destination(screen, game));
    }
    controls
}

fn install_options(screen: &Screen, game: &Game, target: &Installation) -> Vec<Control> {
    let t = screen.t;
    let mut rows = Vec::new();
    if game.has_optiscaler() {
        let choice = |value: &str, label| RadioChoice {
            value: value.into(),
            label: t.get(label).into(),
            detail: String::new(),
            enabled: true,
        };
        let value = match target {
            Installation::Full { .. } => FULL,
            Installation::Addon => ADDON,
        };
        rows.push(row(
            t.get("mode"),
            t.get("mode_hint"),
            Control::SegmentedOptions {
                id: MODE.into(),
                value: value.into(),
                choices: vec![choice(ADDON, "mode_addon"), choice(FULL, "mode_full")],
                enabled: true,
            },
        ));
    }
    if let Installation::Full { loader } = target {
        let choices = LOADERS.map(|loader| Choice {
            value: loader.into(),
            label: loader.into(),
        });
        rows.push(row(
            t.get("loader"),
            t.get("loader_hint"),
            Control::Select {
                id: LOADER.into(),
                label: String::new(),
                value: loader.clone(),
                choices: choices.into(),
                enabled: true,
            },
        ));
    }
    rows
}

/// With the folder in sight, the launcher offers to change it.
fn destination(screen: &Screen, game: &Game) -> Control {
    Control::Path {
        label: screen.t.get("destination").into(),
        path: game.directory.clone(),
    }
}

fn installed(screen: &Screen, game: &Game, installation: &Installation) -> Vec<Control> {
    let t = screen.t;
    let on = game.generating();
    let problem = if on { problem(screen, game) } else { None };
    let (badge, detail) = match (on, &problem) {
        (true, None) => ("on", t.get("on_detail")),
        (true, Some(_)) => ("on", ""),
        (false, _) => ("off", t.get("off_detail")),
    };
    let mut controls = vec![status(t.get(badge), detail, on && problem.is_none())];
    if screen.running {
        controls.push(running(screen));
    } else {
        controls.extend(problem);
    }
    controls.push(row(
        t.get("enable"),
        t.get("enable_hint"),
        switch(ENABLED, on, !screen.running),
    ));
    if on && game.provider() == RECORDER {
        controls.push(note(t.get("through_recorder")));
    }
    let open = screen.memory.is_open("files", false);
    let subtitle = match installation {
        Installation::Full { loader } => t.with("files_full", "loader", loader),
        Installation::Addon => t.get("files_addon").into(),
    };
    controls.push(
        screen.expandable("files", t.get("files"), &subtitle, open, || {
            files(screen, game, installation)
        }),
    );
    if open {
        controls.push(destination(screen, game));
    }
    controls
}

/// What keeps ANR from working although it is on, with the button that solves it.
fn problem(screen: &Screen, game: &Game) -> Option<Control> {
    let t = screen.t;
    let warning = |title, text: &str, id, label| {
        let action = button(id, t.get(label), true);
        let tone = StatusTone::Danger;
        card("runner-warning", tone, t.get(title), text, Some(action))
    };
    if !game.menu() {
        let text = t.get("menu_off_text");
        return Some(warning("menu_off", text, MENU_ON, "menu_turn_on"));
    }
    let provider = game.provider();
    if [ANR, RECORDER].contains(&provider) {
        return None;
    }
    let text = t.with("other_provider_text", "name", provider);
    Some(warning("other_provider", &text, USE_ANR, "use_anr"))
}

fn files(screen: &Screen, game: &Game, installation: &Installation) -> Vec<Control> {
    let t = screen.t;
    let ready = Package::Anr.ready(screen.root);
    let editable = !screen.running;
    let question = match installation {
        Installation::Full { .. } => "uninstall_full_confirm",
        Installation::Addon => "uninstall_addon_confirm",
    };
    let found = |label: &str, present: bool| StatusItem {
        label: label.into(),
        value: t.get(if present { "present" } else { "absent" }).into(),
        present,
    };
    let mut controls = vec![
        row(
            t.get("update_files"),
            t.get(if ready {
                "update_files_hint"
            } else {
                "error_missing_anr"
            }),
            button(UPDATE, t.get("update"), ready && editable),
        ),
        row(
            t.get("uninstall"),
            t.get("uninstall_hint"),
            danger(REMOVE, t.get("uninstall"), editable, t.get(question)),
        ),
        Control::Inventory {
            label: t.get("inventory").into(),
            hint: String::new(),
            items: vec![
                found("Apex Neural Rendering", true),
                found("OptiScaler.ini", game.has_optiscaler()),
                found("nr-record", game.has_recorder()),
            ],
        },
    ];
    if !game.has_optiscaler() {
        controls.push(paragraph(t.get("optiscaler_gone")));
    }
    controls
}
