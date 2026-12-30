//! Tests of the pages, one module per screen.
mod busy;
mod catalog_pages;
mod copies;
mod covers;
mod download_queue;
mod game_pages;
mod log_page;
mod mod_list;

use super::*;
use crate::compat::paths;
use peligames_addon_kit::native_ui::View;
use serde_json::json;
use std::{fs, io::Write};

pub(super) fn fixture_root(tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "peligames-nexus-native-{tag}-{}-{}",
        std::process::id(),
        uuid::Uuid::new_v4()
    ));
    fs::create_dir_all(&dir).unwrap();
    dir
}

pub(super) fn call_view(svc: &mut Service, host: &Value, ctx: &Value) -> View {
    let raw = svc
        .handle(
            "native.view",
            json!({
                "host": host,
                "request": { "context": ctx, "action": null }
            }),
        )
        .unwrap();
    let v: View = serde_json::from_value(raw).unwrap();
    ui::validate(&v).unwrap();
    v
}

pub(super) fn call_action(svc: &mut Service, host: &Value, ctx: &Value, id: &str, val: Option<&str>) {
    svc.handle(
        "native.action",
        json!({
            "host": host,
            "request": {
                "context": ctx,
                "action": { "id": id, "value": val }
            }
        }),
    )
    .unwrap();
}

/// Leaves an archive in the list of mods, not installed, and returns the id of the game.
pub(super) fn add_to_list(svc: &mut Service, host: &Value, ctx: &Value, archive: &str) -> String {
    call_view(svc, host, ctx);
    let game_id = svc.state.active_game_id.clone().expect("active game id");
    svc.rt.block_on(crate::commands::api::import_archive(&game_id, archive)).unwrap();
    game_id
}

/// Runs an action whose work continues in the background and returns its outcome.
pub(super) fn finish_job(svc: &mut Service, host: &Value, ctx: &Value, id: &str, val: &str) -> Value {
    let started = svc
        .handle(
            "native.action",
            json!({ "host": host, "request": { "context": ctx, "action": { "id": id, "value": val } } }),
        )
        .unwrap();
    let job = started["job"].as_u64().expect("background job");
    loop {
        let status = svc.handle("job.inspect", json!({ "id": job })).unwrap();
        if status["done"] == true {
            return status;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

pub(super) fn installed_rows(view: &View) -> Vec<(String, String, Option<ui::ReorderItem>)> {
    let left = view.categories[0].sections[0]
        .controls
        .iter()
        .find_map(|control| match control {
            ui::Control::Split { left, .. } => Some(left),
            _ => None,
        })
        .expect("mod list");
    left.iter()
        .find_map(|control| match control {
            ui::Control::ScrollList { items, .. } => Some(items),
            _ => None,
        })
        .unwrap()
        .iter()
        .filter_map(|item| match item {
            ui::Control::Item { badge, title, reorder, .. } => {
                Some((badge.clone().unwrap(), title.clone(), reorder.clone()))
            }
            _ => None,
        })
        .collect()
}

/// A folder with a game the add-on supports, and the contexts the host sends.
pub(super) struct Fixture {
    pub root: std::path::PathBuf,
    pub host: Value,
    pub game: Value,
    pub hub: Value,
}

impl Fixture {
    pub fn valheim(tag: &str) -> Self {
        let root = fixture_root(tag);
        let component = root.join("components/addons/nexus");
        let game = root.join("FakeValheim");
        fs::create_dir_all(&component).unwrap();
        fs::create_dir_all(game.join("valheim_Data")).unwrap();
        fs::write(game.join("valheim.x86_64"), b"\x7fELFfixture").unwrap();
        fs::write(game.join("valheim_Data/globalgamemanagers"), b"fixture").unwrap();
        Self {
            host: json!({ "component_directory": component }),
            game: json!({
                "language": "pt-BR", "directory": game, "native_game": true, "game_name": "Valheim"
            }),
            hub: json!({ "language": "pt-BR", "directory": null, "native_game": false }),
            root,
        }
    }
}

impl Fixture {
    /// A mod archive with one file inside.
    pub fn archive(&self, name: &str, file: &str) -> String {
        self.archive_with(name, &[(file, name)])
    }

    pub fn archive_with(&self, name: &str, files: &[(&str, &str)]) -> String {
        let path = self.root.join(format!("{name}.zip"));
        let mut zip = zip::ZipWriter::new(fs::File::create(&path).unwrap());
        for (file, content) in files {
            zip.start_file(*file, zip::write::FileOptions::default()).unwrap();
            zip.write_all(content.as_bytes()).unwrap();
        }
        zip.finish().unwrap();
        path.to_string_lossy().into_owned()
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        paths::reset_for_test();
        let _ = fs::remove_dir_all(&self.root);
    }
}

pub(super) fn ids(view: &View) -> Vec<&str> {
    view.categories.iter().map(|category| category.id.as_str()).collect()
}

/// Everything a category shows, searchable by id or text.
pub(super) fn shown(view: &View, id: &str) -> String {
    let category = view.categories.iter().find(|category| category.id == id);
    serde_json::to_string(category.unwrap_or_else(|| panic!("no {id} category"))).unwrap()
}

/// Symbols drawn as text vary with the font of each system: the pages use icons.
#[test]
fn no_page_draws_an_icon_with_a_character() {
    fn check(folder: &std::path::Path) {
        for entry in fs::read_dir(folder).unwrap().map(|entry| entry.unwrap().path()) {
            if entry.is_dir() {
                check(&entry);
            } else if !entry.ends_with("tests/mod.rs") && !entry.ends_with("catalog/plain_text.rs") {
                let source = fs::read_to_string(&entry).unwrap();
                let symbol = source.chars().find(|symbol| "🔒⚠▴▾✓✕↑↓←→★".contains(*symbol));
                assert!(symbol.is_none(), "{}: {symbol:?}", entry.display());
            }
        }
    }
    check(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/native"));
}
