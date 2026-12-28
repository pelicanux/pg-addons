//! nr-record in this game: capture frames, then look at them side by side.
use super::{
    Screen,
    controls::{button, card, danger, folder, note, row, section, status},
    downloads::needed,
    fields::{RECORDER_ADVANCED, RECORDER_KEYS, rows},
    game_view::running,
};
use crate::{
    component::{Package, recordings},
    game::{Game, RECORDER},
};
use peligames_addon_kit::native_ui::{Control, Section, StatusTone};

pub(super) const DOWNLOAD: &str = "record.download.primary";
pub(super) const INSTALL: &str = "record.install.primary";
pub(super) const ENABLE: &str = "record.enable.primary";
pub(super) const REMOVE: &str = "record.remove";
pub(super) const VIEWER: &str = "record.viewer";
pub(super) const OPEN_GAME: &str = "record.game.primary";

pub(super) fn sections(screen: &Screen, game: &Game) -> Vec<Section> {
    let controls = if game.has_recorder() {
        installed(screen, game)
    } else {
        vec![next_step(screen, game)]
    };
    vec![section(controls), section(tools(screen, VIEWER))]
}

fn next_step(screen: &Screen, game: &Game) -> Control {
    let t = screen.t;
    let step = |icon, title, text, id, label| {
        let action = button(id, t.get(label), true);
        let tone = StatusTone::Accent;
        card(icon, tone, t.get(title), t.get(text), Some(action))
    };
    if !game.has_optiscaler() {
        step(
            "library-info",
            "record_needs",
            "record_needs_text",
            OPEN_GAME,
            "record_needs_open",
        )
    } else if !Package::Recorder.ready(screen.root) {
        let texts = ["record_missing", "record_missing_text"];
        needed(screen, Package::Recorder, DOWNLOAD, texts)
    } else if screen.running {
        running(screen)
    } else {
        step(
            "check",
            "record_ready",
            "record_ready_text",
            INSTALL,
            "record_install",
        )
    }
}

fn installed(screen: &Screen, game: &Game) -> Vec<Control> {
    let t = screen.t;
    let [record, capture] = RECORDER_KEYS.each_ref().map(|field| field.value(game));
    let chosen = game.provider() == RECORDER;
    let on = chosen && game.generating();
    let detail = if on {
        t.with("record_on_detail", "record", record)
            .replace("{capture}", capture)
    } else {
        String::new()
    };
    let badge = if on { "on" } else { "off" };
    let mut controls = vec![status(t.get(badge), &detail, on)];
    if screen.running {
        controls.push(running(screen));
    } else if !chosen {
        controls.push(card(
            "runner-warning",
            StatusTone::Accent,
            t.get("record_off"),
            t.get("record_off_text"),
            Some(button(ENABLE, t.get("record_turn_on"), true)),
        ));
    } else if !on {
        controls.push(note(t.get("record_needs_generation")));
    }
    controls.extend(rows(&RECORDER_KEYS, screen, game));
    controls.push(screen.expandable(
        "capture",
        t.get("advanced"),
        t.get("record_advanced_hint"),
        screen.memory.is_open("capture", false),
        || rows(&RECORDER_ADVANCED, screen, game),
    ));
    controls.push(row(
        t.get("record_remove"),
        t.get("record_remove_hint"),
        danger(
            REMOVE,
            t.get("remove"),
            !screen.running,
            t.get("record_remove_confirm"),
        ),
    ));
    controls
}

/// The comparison program and the recordings, which do not depend on one game.
pub(super) fn tools(screen: &Screen, viewer: &str) -> Vec<Control> {
    let t = screen.t;
    let mut controls = Vec::new();
    if Package::Recorder.ready(screen.root) {
        controls.push(row(
            t.get("viewer"),
            t.get("viewer_hint"),
            button(viewer, t.get("open"), true),
        ));
    }
    if let Some(path) = recordings().filter(|path| path.is_dir()) {
        controls.push(row(t.get("recordings"), "", folder(t.get("open"), path)));
    }
    controls
}
