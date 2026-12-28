#[path = "../../tests/fixtures.rs"]
mod fixtures;
use fixtures::Fixture;
use peligames_addon_kit::protocol::LaunchContext;
use serde_json::{json, Value};
use std::{fs, process::Command};
fn command(f: &Fixture, enabled: bool, profile: std::path::PathBuf) -> Command {
    launch(f, json!({"profile":profile,"enabled":enabled}))
}
fn launch(f: &Fixture, settings: Value) -> Command {
    let context = LaunchContext {
        component_directory: f.0.clone(),
        settings,
        gamescope: false,
        monitoring: false,
        options: vec![],
    };
    let mut command = Command::new(env!("CARGO_BIN_EXE_peligames-mako-service"));
    command
        .env_clear()
        .env("PATH", "/bin:/usr/bin")
        .env("HOME", &f.0)
        .arg("--peligames-launch")
        .arg(serde_json::to_string(&context).unwrap())
        .arg("--");
    command
}
#[test]
fn native_service_preserves_arguments_environment_and_exit_status() {
    let f = Fixture::new();
    let profile = f.profile();
    let config = fs::read(profile.with_extension("toml")).unwrap();
    let output = command(&f, true, profile.clone())
        .env("KEEP", "yes")
        .env("VK_INSTANCE_LAYERS", "VK_LAYER_NR")
        .args([
            "/bin/sh",
            "-c",
            "printf '%s\\n' \"$KEEP\" \"$MAKO_PROFILE\" \"$VK_INSTANCE_LAYERS\" \"$@\"; exit 23",
            "fixture",
            "space arg",
            ";literal",
            "ç",
        ])
        .output()
        .unwrap();
    assert_eq!(
        output.status.code(),
        Some(23),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        "yes\nPeliGames\nVK_LAYER_MAKO_render:VK_LAYER_NR\nspace arg\n;literal\nç\n"
    );
    assert_eq!(fs::read(profile.with_extension("toml")).unwrap(), config);
}
#[test]
fn disabled_launch_does_not_require_profile_or_runtime() {
    let f = Fixture::new();
    let output = command(&f, false, f.0.join("missing.sh"))
        .args(["/bin/sh", "-c", "exit 17"])
        .output()
        .unwrap();
    assert_eq!(
        output.status.code(),
        Some(17),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}
#[test]
fn a_script_of_an_older_version_opens_through_the_service() {
    let f = Fixture::new();
    let selection = json!({"enabled":true,"legacy_profile":f.profile(),"overlay_enabled":false});
    let output = launch(&f, selection)
        .args(["/bin/sh", "-c", "printf '%s' \"$VK_INSTANCE_LAYERS\""])
        .output()
        .unwrap();
    let error = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{error}");
    assert_eq!(output.stdout, b"VK_LAYER_MAKO_render");
}
#[test]
fn conflicting_environment_and_external_profile_are_rejected_before_the_game() {
    let f = Fixture::new();
    let profile = f.profile();
    let output = command(&f, true, profile)
        .env("PROTON_MLFG_UPGRADE", "1")
        .arg("/bin/true")
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("Turn off HDR"));
    let output = command(&f, true, f.0.join("foreign.sh"))
        .arg("/bin/true")
        .output()
        .unwrap();
    assert!(!output.status.success());
}
/// The host adds `enabled` to the data of the selection and hands it to the launch entrypoint.
#[test]
fn a_choice_made_on_screen_is_the_one_the_launch_uses() {
    let f = Fixture::new();
    f.runtime();
    let service = peligames_mako_service::Service::new().unwrap();
    let mut selection = Value::Null;
    let mut act = |id: &str, value: &str| {
        let request = json!({
            "context": {
                "language": "en",
                "directory": null,
                "native_game": false,
                "app_id": "Steam:native::10",
                "game_name": "Fixture Game",
                "launch": {"supported": true, "directory": f.0, "selection": selection},
            },
            "action": {"id": id, "value": value},
        });
        let host = json!({"component_directory": f.0});
        let answer = service
            .handle("native.action", json!({"host": host, "request": request}))
            .unwrap();
        selection = answer["launch"]["selection"].clone();
        let mut settings = selection["data"].clone();
        settings["enabled"] = selection["enabled"].clone();
        settings
    };
    let layers = |settings: Value| {
        let output = launch(&f, settings)
            .args(["/bin/sh", "-c", "printf '%s' \"$VK_INSTANCE_LAYERS\""])
            .output()
            .unwrap();
        let error = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{error}");
        String::from_utf8(output.stdout).unwrap()
    };
    act("game.enabled", "true");
    let on = act("game.multiplier", "3");
    let profile = std::path::PathBuf::from(on["profile"].as_str().unwrap());
    let config = fs::read_to_string(profile.with_extension("toml")).unwrap();
    assert!(config.contains("multiplier = 3"));
    assert_eq!(layers(on), "VK_LAYER_MAKO_render");
    assert_eq!(layers(act("game.enabled", "false")), "");
}
