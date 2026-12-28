//! One line in the game's overview, only while the game opens with MAKO.
use super::{category, game::Game, game_view::frames, section, Text, TITLE};
use peligames_addon_kit::native_ui::{Category, Control};

pub(super) fn tab(t: Text, game: &Game) -> Option<Category> {
    game.active().then(|| {
        let mut tab = category("overview", TITLE, "settings", "");
        tab.sections = vec![section(
            "",
            vec![Control::Text {
                label: TITLE.into(),
                text: frames(t, &game.saved),
            }],
        )];
        tab
    })
}
