//! Four sentences in the order of use, and the way to other launchers.
use super::{Control, Game, Text};
use crate::native::paragraph;

/// The launcher replaces this button with its own instructions.
const PELIRUN: &str = "pelirun";

pub(super) fn controls(t: Text, game: &Game) -> Vec<Control> {
    let mut controls: Vec<_> = ["usage_1", "usage_2", "usage_3", "usage_4"]
        .map(|key| paragraph(t.get(key)))
        .into();
    if game.launch.is_some_and(|launch| launch.gamescope) {
        controls.push(paragraph(t.get("usage_gamescope")));
    }
    controls.push(Control::Host {
        id: PELIRUN.into(),
        label: t.get("pelirun").into(),
        enabled: !game.running,
    });
    controls
}
