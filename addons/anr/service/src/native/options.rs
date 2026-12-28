//! Options of the frames, with good defaults; the rest waits in closed cards.
use super::{
    Screen,
    controls::section,
    fields::{ADVANCED, COMMON, OPTISCALER, rows},
    game_view::running,
};
use crate::game::Game;
use peligames_addon_kit::native_ui::Section;

pub(super) fn sections(screen: &Screen, game: &Game) -> Vec<Section> {
    let t = screen.t;
    let mut controls = Vec::new();
    if screen.running {
        controls.push(running(screen));
    }
    let installed = game.installation.is_some();
    if installed {
        controls.extend(rows(&COMMON, screen, game));
        controls.push(screen.expandable(
            "advanced",
            t.get("advanced"),
            t.get("advanced_hint"),
            screen.memory.is_open("advanced", false),
            || rows(&ADVANCED, screen, game),
        ));
    }
    if game.has_optiscaler() {
        controls.push(screen.expandable(
            "optiscaler",
            "OptiScaler",
            t.get("optiscaler_hint"),
            screen.memory.is_open("optiscaler", !installed),
            || rows(&OPTISCALER, screen, game),
        ));
    }
    vec![section(controls)]
}
