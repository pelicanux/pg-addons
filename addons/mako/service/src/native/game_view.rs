//! "Neste jogo": the switch, the two choices most people make and what is in the way.
mod blockers;

use super::{
    apply, button, category, fields, game::single_model, game::Game, row, section, switch, text,
    Outcome, Text,
};
use crate::Service;
use peligames_addon_kit::native_ui::{Category, Control, RadioChoice, StatusTone};
use peligames_mako::Settings;
use serde_json::Value;
use std::path::Path;

pub(super) const TAB: &str = "game";
const MANAGE: &str = "game.manage";
const RECHECK: &str = "game.recheck";
const USE_DOWNLOADED: &str = "game.downloaded";

pub(super) fn frame(t: Text) -> Category {
    category(TAB, t.get("game"), "settings", t.get("game.hint"))
}

pub(super) fn tab(t: Text, game: &Game) -> Category {
    let mut tab = frame(t);
    let controls = if !game.launch.supported {
        vec![text(t.get("game.unsupported"))]
    } else if game.running && !game.launch.flatpak {
        open_game(t, game)
    } else {
        closed_game(t, game)
    };
    tab.sections = vec![section("", controls)];
    tab
}

fn closed_game(t: Text, game: &Game) -> Vec<Control> {
    let blocker = blockers::find(game);
    let mut controls: Vec<_> = blocker
        .as_ref()
        .map(|blocker| blockers::card(t, blocker))
        .into_iter()
        .collect();
    controls.push(row(
        t.get("game.enable"),
        t.get(match game.enabled {
            true if game.active() => "game.on",
            true => "game.on.unused",
            false => "game.off",
        }),
        switch(
            fields::ENABLED,
            game.enabled,
            !game.running && (game.enabled || blocker.is_none()),
        ),
    ));
    if !game.enabled {
        if !game.launch.competing.is_empty() {
            controls.push(note(t.get("game.exclusive")));
        }
        return controls;
    }
    if !game.active() {
        return controls;
    }
    let settings = game.settings();
    controls.push(multiplier(t, settings));
    if !single_model(settings) && settings.frame_generation_model == "mako-fg" {
        let modes = [
            ("quality", "mode.quality", ""),
            ("balanced", "mode.balanced", t.get("recommended")),
            ("performance", "mode.performance", ""),
            ("extra-performance", "mode.extra_performance", ""),
        ]
        .map(|(value, label, detail)| option(value, t.get(label), detail));
        controls.push(row(
            t.get("mode"),
            t.get("mode.hint"),
            options(fields::MODE, &settings.mako_fg_mode, modes.into()),
        ));
    }
    if !settings.live_enabled {
        controls.push(status(
            StatusTone::Muted,
            t.get("paused"),
            t.get("paused.hint"),
            button(fields::RESUME, t.get("resume")),
        ));
    }
    controls
}

fn open_game(t: Text, game: &Game) -> Vec<Control> {
    if !game.enabled {
        return vec![text(t.get("running.off"))];
    }
    let settings = &game.saved;
    let card = if settings.live_enabled {
        status(
            StatusTone::Success,
            t.with("running.generating", "frames", &frames(t, settings)),
            "",
            button(fields::PAUSE, t.get("pause")),
        )
    } else {
        status(
            StatusTone::Muted,
            t.get("running.paused"),
            "",
            button(fields::RESUME, t.get("resume")),
        )
    };
    vec![card, multiplier(t, settings), note(t.get("running.note"))]
}

/// How the frames are generated, in a few characters.
pub(super) fn frames(t: Text, settings: &Settings) -> String {
    if settings.adaptive {
        t.get("adaptive").into()
    } else {
        format!("{}×", settings.multiplier)
    }
}

fn multiplier(t: Text, settings: &Settings) -> Control {
    let choices = (2..=5).map(|times| option(&times.to_string(), &format!("{times}×"), ""));
    row(
        t.get("multiplier"),
        t.get(if settings.adaptive {
            "multiplier.adaptive"
        } else {
            "multiplier.hint"
        }),
        options(
            fields::MULTIPLIER,
            &settings.multiplier.to_string(),
            choices.collect(),
        ),
    )
}

pub(super) fn option(value: &str, label: &str, detail: &str) -> RadioChoice {
    RadioChoice {
        value: value.into(),
        label: label.into(),
        detail: detail.into(),
        enabled: true,
    }
}

pub(super) fn options(id: &str, value: &str, choices: Vec<RadioChoice>) -> Control {
    Control::SegmentedOptions {
        id: id.into(),
        value: value.into(),
        choices,
        enabled: true,
    }
}

pub(super) fn note(text: &str) -> Control {
    Control::AccentNote {
        icon: "library-info".into(),
        text: text.into(),
    }
}

fn status(tone: StatusTone, title: impl Into<String>, subtitle: &str, action: Control) -> Control {
    Control::StatusCard {
        icon: if matches!(tone, StatusTone::Success) {
            "check"
        } else {
            "hub-pause"
        }
        .into(),
        tone,
        title: title.into(),
        subtitle: subtitle.into(),
        body: Vec::new(),
        actions: vec![action],
    }
}

pub(super) fn action(
    service: &Service,
    root: &Path,
    game: &Game,
    id: &str,
    value: &str,
) -> Outcome {
    match id {
        MANAGE => {
            service.drafts.jump(&game.key, super::management::TAB);
            Ok(Value::Null)
        }
        RECHECK => Ok(Value::Null),
        USE_DOWNLOADED => {
            let version = game.downloaded().unwrap_or_default();
            apply::change(service, root, game, fields::VERSION, version)
        }
        _ => apply::change(service, root, game, id, value),
    }
}
