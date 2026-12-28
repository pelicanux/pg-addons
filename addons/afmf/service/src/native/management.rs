//! The page "Manage": the state of the component and the versions kept on the computer.
use super::{
    button, category, component, downloads, note, paragraph, section, Category, Context, Control,
    Section, Service, Text,
};
use peligames_addon_kit::managed::{Component, Particular};
use peligames_afmf::{releases, runtime};
use std::path::Path;

pub(super) const ID: &str = "management";
const PROJECT: &str = "https://github.com/serialexperimentslainnnn/afmf-linux";

pub(super) fn page(
    service: &Service,
    root: &Path,
    t: Text,
    state: &component::State,
    context: &Context,
) -> Category {
    let enabled = !context.running;
    let mut main = Vec::new();
    if !enabled {
        main.push(note(t.get("blocked_running")));
    }
    main.push(card(service, root, t, state, context));
    if context.game_id.is_none() && state.ready {
        main.push(note(t.get("hub_hint")));
    }
    let mut sections = vec![section("", main)];
    let kept = versions(t, state, enabled);
    if !kept.controls.is_empty() {
        sections.push(kept);
    }
    let project = Control::Link {
        label: t.get("project").into(),
        url: PROJECT.into(),
    };
    sections.push(section(
        "",
        vec![Control::Inline {
            controls: vec![project],
        }],
    ));
    let mut page = category(
        ID,
        t.get("tab_manage"),
        "download",
        t.get("tab_manage_hint"),
        sections,
    );
    // The card already carries the title and the explanation.
    page.hide_header = true;
    page
}

fn card(
    service: &Service,
    root: &Path,
    t: Text,
    state: &component::State,
    context: &Context,
) -> Control {
    let installed = state.stored();
    let checked = releases::checked(root);
    let newer = releases::version(&state.latest) > releases::version(&state.current);
    let details = (newer && !state.compatible).then(|| {
        let text = t.with("update_incompatible", "version", &state.latest);
        paragraph(text)
    });
    // The component storage is only missing when its path is not usable, which the state refuses.
    let folder = installed.and_then(|version| runtime::location(root, version).ok());
    let component = Component {
        id: downloads::ID,
        language: &context.language,
        title: t.get("title"),
        text: t.get("tab_manage_hint"),
        installed,
        latest: checked.map(|_| state.newest()),
        checked,
        status: service.native.activity.status(downloads::ID),
        folder: folder.as_deref().unwrap_or(root),
        repair_question: t.get("repair_confirm"),
        remove_question: t.get("remove_confirm"),
        details: details.into_iter().collect(),
    };
    component.card_of(Particular {
        incomplete: !state.ready,
        locked: context.running,
        ..Default::default()
    })
}

/// The other versions, to go back to one or to free space.
fn versions(t: Text, state: &component::State, enabled: bool) -> Section {
    let shown = state.stored();
    let item = |version: &str, subtitle: &str, actions| Control::Item {
        badge: None,
        leading: Vec::new(),
        title: version.into(),
        subtitle: subtitle.into(),
        accent: None,
        actions,
        reorder: None,
    };
    let others = state.versions.iter().filter(|own| !own.current);
    let usable = others.map(|own| {
        let mut actions = Vec::new();
        if own.compatible {
            let id = format!("{}{}", downloads::SELECT, own.version);
            actions.push(button(id, t.get("use"), enabled));
        }
        actions.push(remove(t, &own.version, enabled));
        item(&own.version, "", actions)
    });
    let damaged = state
        .damaged
        .iter()
        .filter(|own| Some(own.as_str()) != shown);
    let damaged = damaged.map(|version| {
        let actions = vec![remove(t, version, enabled)];
        item(version, t.get("damaged_version"), actions)
    });
    section(t.get("versions"), usable.chain(damaged).collect())
}

fn remove(t: Text, version: &str, enabled: bool) -> Control {
    Control::Button {
        id: format!("{}{version}", downloads::REMOVE),
        label: t.get("remove").into(),
        enabled,
        danger: true,
        confirmation: Some(t.get("remove_confirm").into()),
    }
}
