//! One line in the overview of the game, only while OptiScaler is in it.
use super::{Category, Section, Text, View, optiscaler::State, text};

const TITLE: &str = "OptiScaler";

/// The launcher shows an enabled page beside the name of the game.
pub(super) fn view(t: &Text, game: Option<&State>) -> View {
    let installed = game.filter(|game| game.installed).map(|_| Category {
        id: "overview".into(),
        label: TITLE.into(),
        icon: "settings".into(),
        hint: String::new(),
        enabled: true,
        hide_header: true,
        sections: vec![Section {
            title: String::new(),
            columns: false,
            controls: vec![text(TITLE.into(), t.get("on"))],
        }],
    });
    View { title: TITLE.into(), categories: installed.into_iter().collect(), ..Default::default() }
}
