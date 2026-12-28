//! What the screens ask the launcher to save is what the launch entrypoint reads.
#![cfg(feature = "native-ui")]
#[path = "../../tests/fixtures.rs"]
mod fixtures;
use fixtures::Fixture;
use peligames_addon_kit::{
    native_ui::{Context, Launch, Selection},
    protocol::LaunchContext,
};
use peligames_afmf_service::Service;
use serde_json::json;
use std::process::Command;

struct Game {
    files: Fixture,
    service: Service,
    selection: Option<Selection>,
}

impl Game {
    fn context(&self) -> Context {
        Context {
            language: "en".into(),
            game_id: Some("game".into()),
            launch: Some(Launch {
                supported: true,
                selection: self.selection.clone(),
                ..Default::default()
            }),
            ..Default::default()
        }
    }

    /// Saves the answer as the launcher does: `enabled` is also written inside the data.
    fn act(&mut self, id: &str, value: &str) {
        let request = json!({"context": self.context(), "action": {"id": id, "value": value}});
        let call = json!({"host": {"component_directory": self.files.0}, "request": request});
        let answer = self.service.handle("native.action", call).unwrap();
        let mut selection: Selection =
            serde_json::from_value(answer["launch"]["selection"].clone()).unwrap();
        selection.data["enabled"] = selection.enabled.into();
        self.selection = Some(selection);
    }

    /// Environment that the game receives, through the real entrypoint and `env` as the game.
    fn environment(&self) -> Vec<String> {
        let context = LaunchContext {
            component_directory: self.files.0.clone(),
            settings: self.selection.clone().unwrap().data,
            gamescope: false,
            monitoring: false,
            options: vec![],
        };
        let output = Command::new(env!("CARGO_BIN_EXE_peligames-afmf-service"))
            .env_clear()
            .env("HOME", &self.files.0)
            .arg("--peligames-launch")
            .arg(serde_json::to_string(&context).unwrap())
            .args(["--", "/usr/bin/env"])
            .output()
            .unwrap();
        let errors = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{errors}");
        let text = String::from_utf8(output.stdout).unwrap();
        text.lines().map(str::to_owned).collect()
    }
}

#[test]
fn choices_made_on_the_screens_reach_the_game() {
    let mut game = Game {
        files: Fixture::new(),
        service: Service::new().unwrap(),
        selection: None,
    };
    game.files.runtime("1.3.1");
    game.act("game.enabled", "on");
    for (id, value) in [
        ("game.tuning.performance_mode", "quality"),
        ("game.tuning.min_fps", "45"),
        ("game.tuning.search_mode", "high"),
        ("game.tuning.fast_motion", "repeat"),
        ("game.tuning.hud_detect", "off"),
        ("game.tuning.pacing", "off"),
    ] {
        game.act(id, value);
    }
    let environment = game.environment();
    for expected in [
        "AFMF_ENABLE=1",
        "AFMF_PERFORMANCE_MODE=quality",
        "AFMF_MIN_FPS=45",
        "AFMF_SEARCH_MODE=high",
        "AFMF_FAST_MOTION_RESPONSE=repeat",
        "AFMF_HUD_DETECT=0",
        "AFMF_PACING=0",
        "VK_INSTANCE_LAYERS=VK_LAYER_AFMF",
    ] {
        let found = environment.iter().any(|line| line == expected);
        assert!(found, "missing {expected}: {environment:?}");
    }

    game.act("game.enabled", "off");
    let environment = game.environment();
    assert!(!environment
        .iter()
        .any(|line| line.starts_with("AFMF_ENABLE")));
    // Turning it off keeps the options for the next time.
    game.act("game.enabled", "on");
    assert!(game.environment().contains(&"AFMF_MIN_FPS=45".into()));
}

#[test]
fn a_game_opens_with_what_the_screens_show_for_unusable_settings() {
    let mut game = Game {
        files: Fixture::new(),
        service: Service::new().unwrap(),
        selection: None,
    };
    game.files.runtime("1.3.1");
    for data in [
        json!({"enabled": true, "performance_mode": "balanced", "min_fps": 45}),
        json!({"enabled": true, "min_fps": 300}),
        json!({"enabled": true, "min_fps": "45"}),
    ] {
        game.selection = Some(Selection {
            enabled: true,
            data,
        });
        let request = json!({"context": game.context(), "action": null});
        let call = json!({"host": {"component_directory": game.files.0}, "request": request});
        let view = game.service.handle("native.view", call).unwrap();
        let (main, options) = (&view["categories"][0], &view["categories"][1]);
        assert!(main.to_string().contains("Applies the next time"));
        assert!(options.to_string().contains("\"value\":30"));
        let environment = game.environment();
        for expected in [
            "AFMF_ENABLE=1",
            "AFMF_PERFORMANCE_MODE=auto",
            "AFMF_MIN_FPS=30",
        ] {
            assert!(environment.contains(&expected.into()), "{environment:?}");
        }
    }
}

#[test]
fn a_choice_made_by_an_old_version_opens_the_game_and_is_replaced_by_the_first_one() {
    let mut game = Game {
        files: Fixture::new(),
        service: Service::new().unwrap(),
        selection: None,
    };
    game.files.runtime("1.3.1");
    let own = json!({"enabled": true, "min_fps": 45, "pacing": false});
    let script =
        json!({"enabled": true, "legacy_profile": "/old/game.sh", "overlay_enabled": false});
    for (data, min_fps, pacing) in [(own, 45, "1"), (script, 30, "0")] {
        game.selection = Some(Selection {
            enabled: true,
            data,
        });
        let environment = game.environment();
        assert!(environment.contains(&"AFMF_ENABLE=1".into()));
        assert!(environment.contains(&format!("AFMF_MIN_FPS={min_fps}")));

        // Pacing was off in the first one and on, the default, in the other.
        let value = if pacing == "1" { "on" } else { "off" };
        game.act("game.tuning.pacing", value);
        let environment = game.environment();
        assert!(environment.contains(&format!("AFMF_PACING={pacing}")));
        assert!(environment.contains(&format!("AFMF_MIN_FPS={min_fps}")));
        let saved = game.selection.as_ref().unwrap();
        assert!(saved.enabled && saved.data.get("legacy_profile").is_none());
    }
}

#[test]
fn the_binary_tells_which_package_it_was_built_for() {
    let output = Command::new(env!("CARGO_BIN_EXE_peligames-afmf-service"))
        .arg("--package-info")
        .output()
        .unwrap();
    let info: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let manifest: serde_json::Value =
        serde_json::from_str(include_str!("../../manifest.native.json")).unwrap();
    for field in ["id", "version", "entrypoints", "capabilities"] {
        assert_eq!(info[field], manifest[field], "{field}");
    }
}
