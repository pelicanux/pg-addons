//! "Redefinir": back to the defaults in this game, after confirming.
use super::{apply, button, category, game::Game, row, section, text, Outcome, Text};
use crate::Service;
use peligames_addon_kit::native_ui::{Category, Control};
use peligames_mako::{Failure, Settings};
use serde_json::Value;
use std::path::Path;

/// Also named in the manifest, for the launcher's own reset page.
const TAB: &str = "reset";
const OPEN: &str = "reset.open";
const CONFIRM: &str = "reset.confirm";
const CANCEL: &str = "reset.cancel";
const DISMISS: &str = "reset.dismiss";

pub(super) fn frame(t: Text) -> Category {
    category(TAB, t.get("reset"), "repair", "")
}

pub(super) fn tab(t: Text, game: &Game) -> Category {
    let mut tab = frame(t);
    let hint = t.get(if game.running {
        "reset.running"
    } else {
        "reset.hint"
    });
    let mut controls = vec![row(
        t.get("reset.title"),
        hint,
        danger(OPEN, t.get("reset"), !game.running),
    )];
    if game.draft.resetting {
        controls.push(Control::Dialog {
            title: t.get("reset.question").into(),
            icon: "repair".into(),
            close_id: DISMISS.into(),
            close_label: t.get("cancel").into(),
            wide: false,
            controls: vec![text(t.get("reset.keeps"))],
            footer: vec![
                button(CANCEL, t.get("cancel")),
                danger(CONFIRM, t.get("reset"), !game.running),
            ],
        });
    }
    tab.sections = vec![section("", controls)];
    tab
}

fn danger(id: &str, label: &str, enabled: bool) -> Control {
    Control::Button {
        id: id.into(),
        label: label.into(),
        enabled,
        danger: true,
        confirmation: None,
    }
}

fn ask(service: &Service, game: &Game, asking: bool) {
    service
        .drafts
        .update(&game.key, |draft| draft.resetting = asking);
}

/// Closing the dialog, which is possible at any moment.
pub(super) fn dismiss(service: &Service, game: &Game, id: &str) -> bool {
    let closing = [CANCEL, DISMISS].contains(&id);
    if closing {
        ask(service, game, false);
    }
    closing
}

pub(super) fn action(service: &Service, root: &Path, game: &Game, id: &str) -> Outcome {
    if game.running {
        return Err(Failure::Running.into());
    }
    match id {
        OPEN => {
            ask(service, game, true);
            Ok(Value::Null)
        }
        CONFIRM => {
            let defaults = Settings {
                flatpak: game.launch.flatpak,
                ..Default::default()
            };
            let outcome = apply::save(service, root, game, defaults, None)?;
            ask(service, game, false);
            Ok(outcome)
        }
        _ => Err(format!("Unknown MAKO control: {id}")),
    }
}
