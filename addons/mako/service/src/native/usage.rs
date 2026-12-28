//! "Como usar": four sentences and the command for other launchers.
use super::{category, project_link, section, text, Text};
use peligames_addon_kit::native_ui::{Category, Control};

pub(super) fn frame(t: Text) -> Category {
    category("usage", t.get("usage"), "library-info", t.get("usage.hint"))
}

pub(super) fn tab(t: Text) -> Category {
    let mut tab = frame(t);
    let pelirun = Control::Host {
        id: "pelirun".into(),
        label: t.get("usage.pelirun").into(),
        enabled: true,
    };
    tab.sections = vec![section(
        "",
        vec![pelirun, text(t.get("usage.requirements")), project_link(t)],
    )];
    tab
}
