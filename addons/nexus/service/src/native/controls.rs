//! Small control builders shared by the pages of the add-on.
use super::UiText;
use peligames_addon_kit::native_ui::{Category, Control, Section, SwitchStyle};

pub(super) fn category(id: &str, label: &str, icon: &str, hint: &str, sections: Vec<Section>) -> Category {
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

pub(super) fn section(title: &str, controls: Vec<Control>) -> Section {
    Section { title: title.into(), columns: false, controls }
}

pub(super) fn row(label: &str, hint: &str, controls: Vec<Control>) -> Control {
    Control::Row { label: label.into(), text: hint.into(), controls }
}

pub(super) fn text(text: &str) -> Control {
    Control::Text { label: String::new(), text: text.into() }
}

pub(super) fn button(id: &str, label: &str, enabled: bool) -> Control {
    Control::Button { id: id.into(), label: label.into(), enabled, danger: false, confirmation: None }
}

/// A button that asks before it acts. The question has to fit in one line of a row.
pub(super) fn danger(id: &str, label: &str, enabled: bool, question: &str) -> Control {
    Control::Button {
        id: id.into(),
        label: label.into(),
        enabled,
        danger: true,
        confirmation: Some(question.into()),
    }
}

/// The switch alone: the row around it carries the words.
pub(super) fn switch(id: &str, checked: bool, enabled: bool) -> Control {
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

/// Moves one entry of an ordered list: `<prefix>.up.<key>` and `<prefix>.down.<key>`.
pub(super) fn arrows(t: &UiText, prefix: &str, key: &str, up: bool, down: bool, enabled: bool) -> Vec<Control> {
    [
        (up, "up", "chevronUp", t.pick("Mover para cima", "Move up")),
        (down, "down", "chevronDown", t.pick("Mover para baixo", "Move down")),
    ]
    .into_iter()
    .filter(|(possible, ..)| *possible)
    .map(|(_, direction, icon, label)| Control::IconButton {
        id: format!("{prefix}.{direction}.{key}"),
        icon: icon.into(),
        label: label.into(),
        enabled,
        danger: false,
        confirmation: None,
    })
    .collect()
}
