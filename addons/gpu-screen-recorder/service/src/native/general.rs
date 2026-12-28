//! Tab "Shortcuts and folder": what applies to every game.
use super::{button, game::Game, note, refusal::refuse, row, Screen, Text};
use crate::{
    service::{error, Service},
    shortcuts::{self, Refusal},
};
use peligames_addon_kit::{
    native_ui::{Category, Control, Section},
    protocol::RpcError,
};
use peligames_gpu_screen_recorder::{
    capture::{self, shortcuts::Preferences},
    failure::FailureKind,
};
use serde_json::Value;

const ID: &str = "general";

type Field = fn(&mut Preferences) -> &mut String;

/// Action id, catalog key and stored field of each in-game shortcut.
const SHORTCUTS: [(&str, &str, Field); 3] = [
    ("general.key.record", "key_record", |p| &mut p.recording),
    ("general.key.replay", "key_replay", |p| &mut p.replay),
    ("general.key.save", "key_save", |p| &mut p.save_replay),
];
const CLEAR: &str = ".clear";

pub(super) fn category(screen: &Screen) -> Category {
    let t = screen.t;
    let mut category = super::category(t, ID, "folder", "general_hint", Vec::new());
    category.sections = vec![
        Section {
            title: t.get("videos_folder"),
            controls: folder(t, screen.capturing()),
            ..Default::default()
        },
        Section {
            title: t.get("game_shortcuts"),
            controls: keys(t),
            ..Default::default()
        },
    ];
    category
}

fn folder(t: &Text, capturing: bool) -> Vec<Control> {
    let mut controls = Vec::new();
    if capturing {
        controls.push(note(t, "folder_locked"));
    }
    let (path, custom) = match capture::storage::info() {
        Ok(info) => (
            home_relative(&info.directory),
            info.directory != info.default_directory,
        ),
        // The saved preference cannot be read: choosing a folder again replaces it.
        Err(_) => (t.get("folder_unreadable"), true),
    };
    let mut actions = vec![Control::FilePicker {
        id: "general.folder.pick".into(),
        label: t.get("folder_pick"),
        hint: String::new(),
        extensions: Vec::new(),
        directory: true,
        enabled: !capturing,
    }];
    if custom {
        actions.push(Control::Button {
            id: "general.folder.default".into(),
            label: t.get("default"),
            enabled: !capturing,
            danger: false,
            confirmation: None,
        });
    }
    controls.push(row(path, t.get("folder_hint"), actions));
    controls
}

fn home_relative(path: &str) -> String {
    std::env::var("HOME")
        .ok()
        .filter(|home| home.len() > 1)
        .and_then(|home| path.strip_prefix(&home).map(str::to_owned))
        .filter(|rest| rest.starts_with('/'))
        .map_or_else(|| path.to_owned(), |rest| format!("~{rest}"))
}

fn keys(t: &Text) -> Vec<Control> {
    let mut saved = capture::shortcut_preferences().unwrap_or_default();
    let mut defaults = Preferences::default();
    let mut controls: Vec<_> = SHORTCUTS
        .iter()
        .map(|(id, key, field)| {
            let value = field(&mut saved).clone();
            let mut actions = vec![Control::KeyBinding {
                id: (*id).into(),
                label: String::new(),
                value: value.clone(),
                default: field(&mut defaults).clone(),
                enabled: true,
            }];
            let hint = if value.is_empty() {
                t.get("key_none")
            } else {
                actions.push(button(t, &format!("{id}{CLEAR}"), "key_none"));
                String::new()
            };
            row(t.get(key), hint, actions)
        })
        .collect();
    controls.push(Control::Text {
        label: String::new(),
        text: t.get("keys_hint"),
    });
    controls
}

pub(super) fn action(
    service: &Service,
    t: &Text,
    game: Option<&Game>,
    id: &str,
    value: String,
) -> Result<Value, RpcError> {
    let directory = match id {
        "general.folder.pick" if value.is_empty() => return Err(error("Missing folder")),
        "general.folder.pick" => Some(value),
        "general.folder.default" => None,
        _ => return set_key(service, t, game, id, value),
    };
    if service.native.start.pending().is_some() {
        return Err(error(t.get("folder_locked")));
    }
    service
        .manager
        .configure_storage(directory)
        .map(|_| Value::Null)
        .map_err(|failure| {
            if failure.kind == FailureKind::Busy {
                return error(t.get("folder_locked"));
            }
            refuse(service, t, game, ID, "folder_refused", failure.message)
        })
}

fn set_key(
    service: &Service,
    t: &Text,
    game: Option<&Game>,
    id: &str,
    value: String,
) -> Result<Value, RpcError> {
    let (id, value) = match id.strip_suffix(CLEAR) {
        Some(id) => (id, String::new()),
        None => (id, value),
    };
    let (_, _, field) = SHORTCUTS
        .iter()
        .find(|(shortcut, ..)| *shortcut == id)
        .ok_or_else(|| error("Unknown recorder shortcut"))?;
    let mut preferences = capture::shortcut_preferences().unwrap_or_default();
    *field(&mut preferences) = value;
    shortcuts::check(&preferences).map_err(|refusal| {
        error(t.get(match refusal {
            Refusal::Unsupported => "key_unsupported",
            Refusal::Repeated => "key_repeated",
            Refusal::Search => "key_search",
            Refusal::Overlay => "key_overlay",
            Refusal::MangoHud => "key_mangohud",
            Refusal::Unreadable => "key_unreadable",
        }))
    })?;
    shortcuts::save(&preferences)
        .map_err(|detail| refuse(service, t, game, ID, "settings_failed", detail))?;
    Ok(Value::Null)
}
