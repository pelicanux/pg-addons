//! The options that are one value in a file: where it is kept, what it accepts and how it is shown.
mod table;

pub(super) use table::{ADVANCED, COMMON, OPTISCALER, RECORDER_ADVANCED, RECORDER_KEYS};

use super::{
    Screen,
    controls::{row, switch_between},
};
use crate::{
    failure::{Failure, Result},
    game::{Game, RECORDER, Setting},
};
use Label::{Name, Told};
use peligames_addon_kit::native_ui::{Choice, Control, RadioChoice};
use peligames_mod_config::ini::flag;

pub(super) struct Field {
    id: &'static str,
    setting: Setting,
    label: &'static str,
    hint: &'static str,
    /// What the program does when the file says nothing, or `auto` where that is not a choice.
    default: &'static str,
    kind: Kind,
}

enum Kind {
    /// The values written when it is on and off.
    Switch([&'static str; 2]),
    Pills(&'static [(&'static str, Label)]),
    List(&'static [(&'static str, Label)]),
    /// The code of one key.
    Shortcut,
}

#[derive(Clone, Copy)]
enum Label {
    /// Written the same in every language.
    Name(&'static str),
    /// A key of the translations.
    Told(&'static str),
}

fn all() -> impl Iterator<Item = &'static Field> {
    COMMON
        .iter()
        .chain(&ADVANCED)
        .chain(&OPTISCALER)
        .chain(&RECORDER_KEYS)
        .chain(&RECORDER_ADVANCED)
}

/// The setting that an action changes, once its value is one that the option accepts.
pub(super) fn change<'a>(id: &str, value: &'a str) -> Result<(Setting, &'a str)> {
    let field = all().find(|field| field.id == id).ok_or(Failure::Value)?;
    let accepted = match &field.kind {
        Kind::Switch(values) => values.contains(&value),
        Kind::Pills(choices) | Kind::List(choices) => {
            choices.iter().any(|(choice, _)| *choice == value)
        }
        Kind::Shortcut => value
            .strip_prefix("0x")
            .is_some_and(|code| u8::from_str_radix(code, 16).is_ok()),
    };
    accepted
        .then_some((field.setting, value))
        .ok_or(Failure::Value)
}

/// OptiScaler may write the same number with other digits.
fn same(value: &str, choice: &str) -> bool {
    value.eq_ignore_ascii_case(choice)
        || matches!((value.parse::<f64>(), choice.parse::<f64>()), (Ok(a), Ok(b)) if a == b)
}

impl Field {
    /// The value in use, as one of the choices when it is one of them.
    pub(super) fn value<'a>(&self, game: &'a Game) -> &'a str {
        let own = game.value(self.setting).unwrap_or(self.default);
        let (Kind::Pills(choices) | Kind::List(choices)) = &self.kind else {
            return own;
        };
        let find = |value: &str| {
            let choice = choices.iter().find(|(choice, _)| same(value, choice));
            choice.map(|(choice, _)| *choice)
        };
        match find(own) {
            Some(choice) => choice,
            None if own.eq_ignore_ascii_case("auto") => self.default,
            None => own,
        }
    }

    pub(super) fn row(&self, screen: &Screen, game: &Game) -> Control {
        let t = screen.t;
        let id = self.id.to_owned();
        let enabled = !screen.running;
        let value = self.value(game);
        let shown = |choices: &'static [(&'static str, Label)]| {
            // The recorder is a choice only where it is installed.
            let offered =
                move |choice: &str| choice != RECORDER || game.has_recorder() || value == RECORDER;
            choices
                .iter()
                .filter(move |(choice, _)| offered(choice))
                .map(move |(choice, label)| {
                    let label = match label {
                        Name(name) => name,
                        Told(key) => t.get(key),
                    };
                    ((*choice).to_owned(), label.to_owned())
                })
        };
        let list = |choices| Control::Select {
            id: id.clone(),
            label: String::new(),
            value: value.into(),
            choices: shown(choices)
                .map(|(value, label)| Choice { value, label })
                .collect(),
            enabled,
        };
        let control = match &self.kind {
            Kind::Switch(values) => {
                let on = flag(Some(value), flag(Some(self.default), false));
                switch_between(&id, on, enabled, *values)
            }
            Kind::Pills(choices) if choices.iter().any(|(choice, _)| *choice == value) => {
                Control::SegmentedOptions {
                    id,
                    value: value.into(),
                    choices: shown(choices)
                        .map(|(value, label)| RadioChoice {
                            value,
                            label,
                            detail: String::new(),
                            enabled: true,
                        })
                        .collect(),
                    enabled,
                }
            }
            // A value written by hand is shown as it is.
            Kind::Pills(choices) | Kind::List(choices) => list(choices),
            Kind::Shortcut => Control::Shortcut {
                id,
                label: String::new(),
                value: value.into(),
                enabled,
            },
        };
        let hint = if self.hint.is_empty() {
            ""
        } else {
            t.get(self.hint)
        };
        row(t.get(self.label), hint, control)
    }
}

pub(super) fn rows(fields: &[Field], screen: &Screen, game: &Game) -> Vec<Control> {
    fields.iter().map(|field| field.row(screen, game)).collect()
}
