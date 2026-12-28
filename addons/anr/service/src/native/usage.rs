//! Four sentences in the order of use, and the way to other launchers.
use super::{
    Screen,
    controls::{paragraph, section},
};
use crate::game::Game;
use peligames_addon_kit::native_ui::{Control, Section};

pub(super) fn sections(screen: &Screen, game: &Game) -> Vec<Section> {
    let t = screen.t;
    let mut controls: Vec<_> = ["usage_1", "usage_2", "usage_3", "usage_4"]
        .map(|key| paragraph(t.get(key)))
        .into();
    controls.push(Control::Host {
        // The launcher replaces this button with its own instructions.
        id: "pelirun".into(),
        label: t.get("pelirun").into(),
        enabled: game.installation.is_some() && !screen.running,
    });
    vec![section(controls)]
}
