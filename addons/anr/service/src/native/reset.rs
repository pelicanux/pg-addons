//! Back to the options that ANR comes with.
use super::{
    Screen,
    controls::{danger, note, row, section},
    game_view::running,
};
use crate::game::Game;
use peligames_addon_kit::native_ui::Section;

pub(super) const RESTORE: &str = "reset.restore";

pub(super) fn sections(screen: &Screen, game: &Game) -> Vec<Section> {
    let t = screen.t;
    if game.installation.is_none() {
        return vec![section(vec![note(t.get("error_not_installed"))])];
    }
    let mut controls = Vec::new();
    if screen.running {
        controls.push(running(screen));
    }
    controls.push(row(
        t.get("reset"),
        t.get("reset_hint"),
        danger(
            RESTORE,
            t.get("reset_action"),
            !screen.running,
            t.get("reset_confirm"),
        ),
    ));
    vec![section(controls)]
}
