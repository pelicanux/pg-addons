//! Daily page of a game: what keeps the mods from working, the mods and where to get more.
mod actions;
use super::{
    controls::{button, text},
    safe_id, UiState, UiText,
};
use crate::commands::api::{self, GameView, ModView};
pub(super) use actions::{handle_action, resolve_mod_id};
use peligames_addon_kit::native_ui::{ActionTile, Category, Control, ReorderItem, Section, StatusTone, SwitchStyle};

pub(super) const ID: &str = "mods";
pub(super) const LAUNCH: &str = "mods.launch.primary";
pub(super) const STOP: &str = "mods.stop_game";

pub(super) fn category(t: &UiText, state: &UiState, game: &GameView, warning: Option<Control>) -> Category {
    let mut controls: Vec<Control> = warning.into_iter().collect();
    if game.running {
        controls.push(running(t));
    }
    if game.mods.is_empty() {
        if !game.detected_mods.is_empty() {
            controls.push(Control::Toolbar {
                text: t
                    .pick("Há mods nesta pasta que não vieram do PeliGames.", "This folder has mods PeliGames didn't add.")
                    .into(),
                controls: vec![launch(t, game)],
            });
        }
        controls.push(Control::EmptyState {
            title: t.pick("Nenhum mod instalado", "No mods installed").into(),
            subtitle: t
                .pick(
                    "Escolha de onde vem o primeiro. Para um arquivo seu não é preciso conta.",
                    "Choose where the first one comes from. A file of yours needs no account.",
                )
                .into(),
            actions: sources(t, game),
        });
    } else {
        controls.push(Control::Split {
            left_percent: 78,
            left: list(t, state, game),
            right: vec![Control::TileGrid { stack: true, tiles: sources(t, game) }],
        });
    }
    Category {
        id: ID.into(),
        label: "Mods".into(),
        icon: "mods".into(),
        hint: String::new(),
        enabled: true,
        hide_header: true,
        sections: vec![Section { title: String::new(), columns: false, controls }],
    }
}

/// Says why the page is locked, instead of only showing it locked.
fn running(t: &UiText) -> Control {
    Control::StatusCard {
        icon: "library-play".into(),
        tone: StatusTone::Accent,
        title: t.pick("O jogo está aberto", "The game is running").into(),
        subtitle: t.pick("Feche o jogo para mudar os mods.", "Close the game to change its mods.").into(),
        body: Vec::new(),
        actions: vec![Control::Button {
            id: STOP.into(),
            label: t.pick("Encerrar o jogo", "Stop the game").into(),
            enabled: true,
            danger: true,
            confirmation: None,
        }],
    }
}

fn launch(t: &UiText, game: &GameView) -> Control {
    Control::LabeledButton {
        id: LAUNCH.into(),
        label: t.pick("Abrir com mods", "Play with mods").into(),
        icon: "library-play".into(),
        enabled: !game.running,
        danger: false,
        quiet: false,
        stretch: false,
        confirmation: None,
    }
}

fn list(t: &UiText, state: &UiState, game: &GameView) -> Vec<Control> {
    let mut controls = vec![toolbar(t, state, game)];
    if state.mod_search_open || !state.mod_filter.is_empty() {
        controls.push(Control::Input {
            id: "mods.filter".into(),
            label: String::new(),
            placeholder: t.pick("Buscar mod instalado", "Search installed mods").into(),
            value: state.mod_filter.clone(),
            submit_label: String::new(),
            enabled: true,
        });
    }
    let query = state.mod_filter.trim().to_ascii_lowercase();
    let mut items: Vec<Control> = game
        .mods
        .iter()
        .enumerate()
        .filter(|(_, item)| query.is_empty() || item.name.to_ascii_lowercase().contains(&query))
        .map(|(index, item)| mod_row(t, state, game, index, item))
        .collect();
    if items.is_empty() {
        items.push(text(t.pick("Nenhum mod instalado corresponde ao filtro.", "No installed mod matches the search.")));
    }
    controls.push(Control::ScrollList { id: "mods.list".into(), max_height: 327, items });
    controls
}

fn mod_row(t: &UiText, state: &UiState, game: &GameView, index: usize, item: &ModView) -> Control {
    let sid = safe_id(&item.id);
    let mut details = Vec::new();
    if !item.installed {
        details.push(t.pick("Baixado, falta instalar", "Downloaded, not installed").to_owned());
    }
    if !item.version.is_empty() {
        details.push(format!("v{}", item.version));
    }
    if item.domain.is_some() {
        details.push("Nexus Mods".into());
    }
    details.push(format!("{:.1} MB", item.size as f64 / 1_048_576.));

    let leading = state.selecting_mods.then(|| Control::Check {
        id: format!("mods.pick.{sid}"),
        label: String::new(),
        hint: String::new(),
        checked: state.selected_mods.contains(&item.id),
        enabled: !game.running,
    });
    let change = if item.installed {
        Control::Switch {
            appearance: SwitchStyle::Rail,
            id: format!("mods.toggle.{sid}"),
            label: String::new(),
            hint: String::new(),
            enabled: !game.running && !game.adapter.is_empty(),
            checked: item.enabled,
            on: "true".into(),
            off: "false".into(),
        }
    } else {
        button(&format!("mods.install.{sid}"), t.pick("Instalar", "Install"), !game.running)
    };
    Control::Item {
        badge: Some((index + 1).to_string()),
        leading: leading.into_iter().collect(),
        title: item.name.clone(),
        subtitle: details.join(" · "),
        accent: (!item.installed || !item.enabled).then_some(false),
        actions: vec![
            icon(&format!("mods.info.{sid}"), "library-info", t.pick("Requisitos e detalhes", "Requirements & details"), true),
            change,
        ],
        reorder: (!game.running && !state.selecting_mods).then(|| ReorderItem {
            action: "mods.reorder".into(),
            group: "mods".into(),
            value: sid,
        }),
    }
}

fn icon(id: &str, icon: &str, label: &str, enabled: bool) -> Control {
    Control::IconButton {
        id: id.into(),
        icon: icon.into(),
        label: label.into(),
        enabled,
        danger: false,
        confirmation: None,
    }
}

fn toolbar(t: &UiText, state: &UiState, game: &GameView) -> Control {
    let search = Control::ToolButton {
        id: "mods.search.toggle".into(),
        icon: "search".into(),
        label: t.pick("Buscar", "Search").into(),
        active: state.mod_search_open || !state.mod_filter.is_empty(),
        enabled: true,
    };
    if !state.selecting_mods {
        return Control::Toolbar {
            text: match game.mods.len() {
                1 => "1 mod".into(),
                count => format!("{count} mods"),
            },
            controls: vec![
                search,
                button("mods.batch.toggle", t.pick("Selecionar vários", "Select multiple"), !game.running),
                launch(t, game),
            ],
        };
    }
    let count = state.selected_mods.len();
    let removable = count > 0 && !game.running;
    let changeable = removable && !game.adapter.is_empty();
    Control::Toolbar {
        text: match count {
            1 => t.pick("1 selecionado", "1 selected").into(),
            count => format!("{count} {}", t.pick("selecionados", "selected")),
        },
        controls: vec![
            search,
            button("mods.batch.toggle", t.pick("Cancelar", "Cancel"), !game.running),
            button("mods.batch.all", t.pick("Selecionar todos", "Select all"), !game.running),
            icon("mods.batch.enable", "connection-chainLinked", t.pick("Ativar selecionados", "Enable selected"), changeable),
            icon("mods.batch.disable", "connection-chainBroken", t.pick("Desativar selecionados", "Disable selected"), changeable),
            Control::IconButton {
                id: "mods.batch.remove".into(),
                icon: "library-trash".into(),
                label: t.pick("Remover selecionados", "Remove selected").into(),
                enabled: removable,
                danger: true,
                confirmation: Some(t.pick("Remover todos os mods selecionados?", "Remove all selected mods?").into()),
            },
        ],
    }
}

/// The three places a mod can come from.
fn sources(t: &UiText, game: &GameView) -> Vec<ActionTile> {
    let tile = |id: &str, label: &str, icon: &str, highlight: bool, extensions: Vec<String>| ActionTile {
        id: id.into(),
        label: label.into(),
        icon: icon.into(),
        enabled: !game.running,
        highlight,
        extensions,
    };
    let catalog = if game.mods.is_empty() { "mods.tile.catalog.empty" } else { "mods.tile.catalog" };
    vec![
        tile(catalog, t.pick("Catálogo Nexus", "Nexus catalog"), "hub-puzzle", true, Vec::new()),
        tile("mods.import", t.pick("Mod Local", "Local Mod"), "plusCircle", false, api::archive_formats()),
        tile("collection.open", t.pick("Coleção", "Collection"), "menu-cube", false, Vec::new()),
    ]
}
