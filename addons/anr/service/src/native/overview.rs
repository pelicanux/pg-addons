//! One line in the overview of the game, only while ANR is in it.
use super::{
    Text, View,
    controls::{category, section, switch},
    game::{ANR, Game},
    game_view::ENABLED,
};
use peligames_addon_kit::native_ui::Control;

const TITLE: &str = "ANR";

/// The launcher shows an enabled page beside the name of the game.
pub(super) fn view(t: Text, game: Option<&Game>) -> View {
    let installed = game.filter(|game| game.installation.is_some());
    let page = installed.map(|game| {
        let on = game.generating() && game.provider() == ANR;
        let line = Control::Text {
            label: TITLE.into(),
            text: t.get(if on { "on" } else { "off" }).into(),
        };
        // The launcher turns it off when another frame generator is chosen.
        let power = switch(ENABLED, on, true);
        let lines = vec![section(vec![line, power])];
        let mut page = category("overview", TITLE, "settings", "", lines);
        page.enabled = on;
        page
    });
    View {
        title: t.get("title").into(),
        categories: page.into_iter().collect(),
        ..Default::default()
    }
}
