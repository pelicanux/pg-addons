//! Local experimental package → verified worker → synthetic game, without a catalog.
#[path = "../../tests/fixtures.rs"]
mod fixtures;
use peligames_addon_kit::{
    manifest::Manifest,
    package,
    registry::Store,
    runtime::{Limits, ServiceHost},
};
use serde_json::{json, Value};
use std::{
    fs,
    path::{Path, PathBuf},
    time::Duration,
};
struct Fixture {
    root: PathBuf,
    store: Store,
}
impl Fixture {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!("peligames-mako-host-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let store = Store {
            packages: root.join("addons"),
            state_file: root.join("settings/addons.json"),
        };
        Self { root, store }
    }
    fn install(&self) {
        let payload = self.root.join("payload");
        fs::create_dir_all(payload.join("bin")).unwrap();
        fs::create_dir(payload.join("ui")).unwrap();
        fs::copy(
            env!("CARGO_BIN_EXE_peligames-mako-service"),
            payload.join("bin/mako-service"),
        )
        .unwrap();
        fs::write(
            payload.join("ui/index.native.json"),
            include_str!("../../ui/index.native.json"),
        )
        .unwrap();
        fs::write(payload.join("LICENSE"), include_str!("../../LICENSE")).unwrap();
        let manifest: Manifest =
            serde_json::from_str(include_str!("../../manifest.native.json")).unwrap();
        let bytes = package::pack(manifest, &payload).unwrap();
        let receipt = package::prepare_local(
            &self.store.packages,
            &bytes,
            &package::digest(&bytes),
            "0.5.5",
            "linux-x86_64",
        )
        .unwrap();
        self.store
            .register(&[receipt], "0.5.5", "linux-x86_64")
            .unwrap();
    }
    async fn call(
        &self,
        host: &ServiceHost,
        method: &str,
        request: Value,
    ) -> Result<Value, String> {
        host.submit(
            self.store.clone(),
            &self.store.read().unwrap(),
            "mako",
            method,
            json!({"host":{"component_directory":self.root.join("component")},"request":request}),
            "0.5.5",
            "linux-x86_64",
        )
        .map_err(|e| e.to_string())?
        .wait()
        .await
        .map_err(|e| e.to_string())
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}
/// What the host sends for a game, with the selection it saved from the last answer.
fn request(directory: &Path, running: bool, selection: &Value, action: Value) -> Value {
    json!({
        "context": {
            "language": "pt-BR",
            "directory": null,
            "native_game": false,
            "running": running,
            "app_id": "Steam:native::10",
            "game_name": "Fixture Game",
            "launch": {"supported": true, "directory": directory, "selection": selection},
        },
        "action": action,
    })
}

#[tokio::test]
async fn local_package_turns_a_game_on_adjusts_it_live_and_stops_after_disable() {
    let f = Fixture::new();
    f.install();
    let host = ServiceHost::new(Limits {
        startup: Duration::from_secs(5),
        request: Duration::from_secs(3),
        ..Default::default()
    });
    let component = fixtures::Fixture(f.root.join("component"));
    component.runtime();
    assert!(host.statuses().is_empty());
    let act = |running, selection: &Value, id: &str, value: &str| {
        let action = json!({"id": id, "value": value});
        f.call(
            &host,
            "native.action",
            request(&f.root, running, selection, action),
        )
    };
    let on = act(false, &Value::Null, "game.enabled", "true")
        .await
        .unwrap();
    let selection = &on["launch"]["selection"];
    assert_eq!(selection["enabled"], true);
    let profile = PathBuf::from(selection["data"]["profile"].as_str().unwrap());
    assert!(profile
        .file_name()
        .unwrap()
        .to_string_lossy()
        .starts_with("fixture-game"));
    act(true, selection, "game.multiplier", "4").await.unwrap();
    let config = fs::read_to_string(profile.with_extension("toml")).unwrap();
    assert!(config.contains("multiplier = 4"));
    let view = f
        .call(
            &host,
            "native.view",
            request(&f.root, false, selection, Value::Null),
        )
        .await
        .unwrap();
    assert_eq!(view["categories"].as_array().unwrap().len(), 5);
    let disabled = f
        .store
        .enable("mako", false, "0.5.5", "linux-x86_64")
        .unwrap();
    host.reconcile(&disabled).await.unwrap();
    assert!(act(false, selection, "game.enabled", "false")
        .await
        .is_err());
    assert!(profile.with_extension("json").exists());
    host.shutdown().await.unwrap();
}

#[test]
fn the_package_recipe_matches_the_service() {
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_peligames-mako-service"))
        .arg("--package-info")
        .output()
        .unwrap();
    let printed: Value = serde_json::from_slice(&output.stdout).unwrap();
    let manifest: Manifest =
        serde_json::from_str(include_str!("../../manifest.native.json")).unwrap();
    assert_eq!(printed, serde_json::to_value(manifest).unwrap());
}
