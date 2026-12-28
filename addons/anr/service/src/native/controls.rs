//! Pieces that the pages share.
use super::Screen;
use peligames_addon_kit::native_ui::{Category, Control, Section, StatusTone, SwitchStyle};

pub(super) const ON: &str = "on";
const OFF: &str = "off";
/// Followed by the name of the card to open or close.
pub(super) const CARD: &str = "card.";

pub(super) fn category(
    id: &str,
    label: &str,
    icon: &str,
    hint: &str,
    sections: Vec<Section>,
) -> Category {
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

pub(super) fn section(controls: Vec<Control>) -> Section {
    Section {
        controls,
        ..Default::default()
    }
}

pub(super) fn row(label: &str, hint: &str, control: Control) -> Control {
    Control::SettingRow {
        label: label.into(),
        hint: hint.into(),
        reorder: None,
        marker: None,
        icon: String::new(),
        controls: vec![control],
    }
}

pub(super) fn button(id: &str, label: &str, enabled: bool) -> Control {
    Control::Button {
        id: id.into(),
        label: label.into(),
        enabled,
        danger: false,
        confirmation: None,
    }
}

/// A button that asks before it acts.
pub(super) fn danger(id: &str, label: &str, enabled: bool, question: &str) -> Control {
    Control::Button {
        id: id.into(),
        label: label.into(),
        enabled,
        danger: true,
        confirmation: Some(question.into()),
    }
}

pub(super) fn switch(id: &str, checked: bool, enabled: bool) -> Control {
    switch_between(id, checked, enabled, [ON, OFF])
}

/// `values` are what the switch sends when it is turned on and off.
pub(super) fn switch_between(
    id: &str,
    checked: bool,
    enabled: bool,
    [on, off]: [&str; 2],
) -> Control {
    Control::Switch {
        appearance: SwitchStyle::Rail,
        id: id.into(),
        label: String::new(),
        hint: String::new(),
        enabled,
        checked,
        on: on.into(),
        off: off.into(),
    }
}

pub(super) fn note(text: &str) -> Control {
    Control::AccentNote {
        icon: "library-info".into(),
        text: text.into(),
    }
}

pub(super) fn paragraph(text: &str) -> Control {
    Control::Text {
        label: String::new(),
        text: text.into(),
    }
}

pub(super) fn folder(label: &str, path: std::path::PathBuf) -> Control {
    Control::FolderButton {
        label: label.into(),
        path,
    }
}

/// One situation, said in a title and a sentence, with the button that solves it.
pub(super) fn card(
    icon: &str,
    tone: StatusTone,
    title: &str,
    text: &str,
    action: Option<Control>,
) -> Control {
    Control::StatusCard {
        icon: icon.into(),
        tone,
        title: title.into(),
        subtitle: text.into(),
        body: Vec::new(),
        actions: action.into_iter().collect(),
    }
}

pub(super) fn status(badge: &str, detail: &str, success: bool) -> Control {
    Control::StatusStrip {
        badge: badge.into(),
        detail: detail.into(),
        success,
        actions: Vec::new(),
    }
}

impl Screen<'_> {
    /// A card that keeps what most people do not need out of sight.
    pub(super) fn expandable(
        &self,
        name: &str,
        title: &str,
        subtitle: &str,
        open: bool,
        body: impl FnOnce() -> Vec<Control>,
    ) -> Control {
        let (icon, label) = if open {
            ("chevronUp", "hide")
        } else {
            ("chevronDown", "show")
        };
        let toggle = Control::LabeledButton {
            id: format!("{CARD}{name}"),
            label: self.t.get(label).into(),
            icon: icon.into(),
            enabled: true,
            danger: false,
            quiet: true,
            stretch: false,
            confirmation: None,
        };
        Control::ExpandableItem {
            id: format!("body.{name}"),
            header: Box::new(Control::Item {
                badge: None,
                leading: Vec::new(),
                title: title.into(),
                subtitle: subtitle.into(),
                accent: None,
                actions: vec![toggle],
                reorder: None,
            }),
            body: open.then(body),
        }
    }
}
