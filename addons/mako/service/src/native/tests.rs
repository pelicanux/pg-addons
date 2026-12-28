//! A game seen by the service as the host presents it.
mod choices;
mod downloads;
#[path = "../../../tests/fixtures.rs"]
mod fixtures;
mod views;

use crate::Service;
use fixtures::Fixture;
use peligames_addon_kit::{
    managed::Shelf,
    native_ui::{self as ui, View},
};
use peligames_mako::Settings;
use serde_json::{json, Value};
use std::{
    fs,
    sync::Arc,
    time::{Duration, Instant},
};

const GAME: &str = "Steam:native::10";

/// A game as the host presents it, keeping the selection between actions like the host does.
struct Host {
    service: Service,
    files: Fixture,
    shelf: Arc<Shelf>,
    context: Value,
}

impl Host {
    fn new() -> Self {
        let files = Fixture::new();
        let game = files.0.join("game");
        fs::create_dir(&game).unwrap();
        let shelf = Arc::new(Shelf::default());
        Self {
            service: Service::with_origin(shelf.clone()).unwrap(),
            shelf,
            context: json!({
                "language": "pt-BR",
                "directory": null,
                "native_game": false,
                "app_id": GAME,
                "game_name": "Fixture",
                "launch": {"supported": true, "directory": game},
            }),
            files,
        }
    }

    fn downloaded() -> Self {
        let host = Self::new();
        host.files.runtime();
        host
    }

    fn enabled() -> Self {
        let mut host = Self::downloaded();
        host.act("game.enabled", "true").unwrap();
        host
    }

    fn call(&self, method: &str, request: Value) -> Result<Value, String> {
        let host = json!({"component_directory": self.files.0});
        self.service
            .handle(method, json!({"host": host, "request": request}))
            .map_err(|e| e.message)
    }

    /// The view in both languages must be valid; the Portuguese one is returned.
    fn view(&self) -> View {
        let mut english = self.context.clone();
        english["language"] = "en-US".into();
        let mut views = [self.context.clone(), english].map(|context| {
            let view = self
                .call("native.view", json!({"context": context, "action": null}))
                .unwrap();
            let view: View = serde_json::from_value(view).unwrap();
            ui::validate(&view).unwrap();
            view
        });
        std::mem::take(&mut views[0])
    }

    fn act(&mut self, id: &str, value: &str) -> Result<Value, String> {
        let action = json!({"id": id, "value": value});
        let mut result = self.call(
            "native.action",
            json!({"context": self.context, "action": action}),
        )?;
        if let Some(id) = result["job"].as_u64() {
            result = self.finish(id)?;
        }
        if let Some(selection) = result["launch"].get("selection") {
            self.context["launch"]["selection"] = selection.clone();
        }
        Ok(result)
    }

    fn finish(&self, id: u64) -> Result<Value, String> {
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            let job = self.call("job.inspect", json!({"id": id}))?;
            if job["done"] == true {
                return match job["error"].as_str() {
                    Some(error) => Err(error.into()),
                    None => Ok(job["result"].clone()),
                };
            }
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn selection(&self) -> &Value {
        &self.context["launch"]["selection"]
    }

    fn saved(&self) -> Settings {
        serde_json::from_value(self.selection()["data"].clone()).unwrap()
    }
}

/// The content of a tab as text, to look for ids and sentences.
fn tab(view: &View, id: &str) -> String {
    let tab = view.categories.iter().find(|tab| tab.id == id).unwrap();
    serde_json::to_string(tab).unwrap()
}

fn enabled_tabs(view: &View) -> Vec<&str> {
    view.categories
        .iter()
        .filter(|tab| tab.enabled)
        .map(|tab| tab.id.as_str())
        .collect()
}

fn shows(view: &View, id: &str, wanted: &[&str]) {
    let tab = tab(view, id);
    for text in wanted {
        assert!(tab.contains(text), "{text} not in {tab}");
    }
}

fn hides(view: &View, id: &str, unwanted: &[&str]) {
    let tab = tab(view, id);
    for text in unwanted {
        assert!(!tab.contains(text), "{text} in {tab}");
    }
}
