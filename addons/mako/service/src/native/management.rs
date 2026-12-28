//! "Gerenciar": the downloaded component, shared by every game. No setting of a game lives here.
use super::{category, downloads, project_link, removal, section, text, Text};
use crate::Service;
use peligames_addon_kit::{
    managed::{Component, Particular},
    native_ui::{Category, Control, StatusTone},
};
use peligames_mako::{
    management,
    versions::{self, Installed},
};
use std::path::Path;

pub(super) const TAB: &str = "management";

pub(super) fn tab(
    service: &Service,
    t: Text,
    language: &str,
    root: &Path,
) -> Result<Category, String> {
    let versions = versions::installed(root, downloads::COMPONENT)?;
    let mut tab = category(TAB, t.get("manage"), "download", t.get("manage.hint"));
    // The card already carries the title and the explanation.
    tab.hide_header = true;
    let in_use = versions.iter().any(|version| version.in_use);
    let component = card(service, t, language, root, in_use)?;
    tab.sections.push(section("", vec![component]));
    let kept: Vec<_> = versions
        .iter()
        .filter(|version| !version.current)
        .map(|version| kept_version(t, version))
        .collect();
    if !kept.is_empty() {
        tab.sections.push(section(t.get("versions"), kept));
    }
    tab.sections.push(section("", vec![project_link(t)]));
    Ok(tab)
}

fn card(
    service: &Service,
    t: Text,
    language: &str,
    root: &Path,
    in_use: bool,
) -> Result<Control, String> {
    let stored = versions::stored(root, downloads::COMPONENT)?;
    if stored.is_none() && !management::supported_platform() {
        return Ok(unsupported(t));
    }
    let known = versions::known(root, downloads::COMPONENT)?;
    let mut details = Vec::new();
    if let Some(version) = &known.refused {
        details.push(text(t.with("update.incompatible", "version", version)));
    }
    if in_use {
        details.push(text(t.get("remove.in_use")));
    }
    let shown = stored.as_ref().map_or(&known.version, |own| &own.version);
    let component = Component {
        id: downloads::ID,
        language,
        title: "MAKO Renderer",
        text: t.get("manage.hint"),
        installed: stored.as_ref().map(|own| own.version.as_str()),
        latest: known.checked.map(|_| known.version.as_str()),
        checked: known.checked,
        status: service.activity.status(downloads::ID),
        folder: &versions::location(root, downloads::COMPONENT, shown)?,
        repair_question: t.get("repair.confirm"),
        remove_question: t.get("remove.confirm"),
        details,
    };
    Ok(component.card_of(Particular {
        incomplete: stored.as_ref().is_some_and(|own| !own.complete),
        in_use,
        ..Default::default()
    }))
}

fn unsupported(t: Text) -> Control {
    Control::StatusCard {
        icon: "download".into(),
        tone: StatusTone::Danger,
        title: t.get("missing.platform").into(),
        subtitle: String::new(),
        body: Vec::new(),
        actions: Vec::new(),
    }
}

fn kept_version(t: Text, version: &Installed) -> Control {
    Control::Row {
        label: version.version.clone(),
        text: if version.in_use {
            t.get("version.in_use").into()
        } else {
            String::new()
        },
        controls: if version.in_use {
            Vec::new()
        } else {
            vec![removal(
                format!("{}{}", downloads::REMOVE_VERSION, version.version),
                t.get("remove"),
                t.get("version.remove"),
            )]
        },
    }
}
