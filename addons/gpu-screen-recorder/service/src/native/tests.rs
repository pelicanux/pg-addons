mod downloads;
mod recording;
mod settings;
mod videos;

use super::*;
use crate::fixture::Profile;
use peligames_addon_kit::native_ui::Context;
use peligames_gpu_screen_recorder::{
    capture::{saved_settings, selection::EncoderSupport, CaptureSupport},
    capture_runtime::RuntimeStatus,
};
use serde_json::json;

pub(super) struct Fixture {
    pub(super) service: Service,
    pub(super) profile: Profile,
    pub(super) context: Context,
}

impl Fixture {
    pub(super) fn new() -> Self {
        let profile = Profile::new();
        let mut service = Service::new();
        // No test runs FFmpeg or the recorder, even when this machine has them.
        service.native.clips = clips::Clips::reading_with(|_, _, _| Ok(Default::default()));
        let directory = profile.root.join("game");
        std::fs::create_dir_all(&directory).unwrap();
        let context = Context {
            language: "pt-BR".into(),
            directory: Some(directory),
            game_id: Some("/games/Hades".into()),
            game_name: Some("Hades".into()),
            launcher: Some("Steam".into()),
            app_id: Some("Steam:native::1145360".into()),
            ..Default::default()
        };
        // The first call also points the core at the disposable profile.
        profile
            .call(&service, "session.status", Value::Null)
            .unwrap();
        let fixture = Self {
            service,
            profile,
            context,
        };
        fixture.recorder(true, true);
        let native = &fixture.service.native;
        native.audio.answer(Ok(Default::default()));
        native.encoders.answer(Ok(EncoderSupport {
            gpu: "Test GPU".into(),
            codecs: vec!["h264".into(), "av1".into()],
            ..Default::default()
        }));
        fixture
    }

    pub(super) fn recorder(&self, installed: bool, ipc: bool) {
        let native = &self.service.native;
        native.support.answer(Ok(CaptureSupport {
            installed,
            ipc,
            portal: true,
            monitors: vec!["DP-1".into()],
            executable: installed.then(|| "/usr/bin/gpu-screen-recorder".into()),
        }));
        native.runtime.answer(Ok(RuntimeStatus {
            installed: installed && ipc,
            stored: (installed && ipc).then(|| "6.1.4".into()),
            version: "6.1.4",
            source: "",
            bytes: 43_000_000,
            directory: self.profile.root.to_string_lossy().into_owned(),
        }));
    }

    pub(super) fn game(&self) -> Game {
        Game::from_context(&self.context).unwrap()
    }

    pub(super) fn view(&self) -> View {
        let request = json!({"context": self.context, "action": null});
        let view = self
            .profile
            .call(&self.service, "native.view", request)
            .unwrap();
        serde_json::from_value(view).unwrap()
    }

    pub(super) fn act(&self, id: &str, value: Option<&str>) -> Result<Value, RpcError> {
        let request = json!({"context": self.context, "action": {"id": id, "value": value}});
        self.profile.call(&self.service, "native.action", request)
    }

    /// Number field of the open page.
    pub(super) fn field(&self, name: &str) -> Value {
        let view = serde_json::to_value(self.view()).unwrap();
        let field = search(&view, &|id| id == name);
        field
            .unwrap_or_else(|| panic!("{name} is not on screen"))
            .clone()
    }

    /// Error of an action that runs as a job, as the launcher receives it.
    pub(super) fn job_error(&self, id: &str) -> String {
        let job = json!({"id": self.act(id, None).unwrap()["job"]});
        loop {
            let state = self
                .profile
                .call(&self.service, "job.inspect", job.clone())
                .unwrap();
            if let Some(error) = state["error"].as_str() {
                return error.into();
            }
            assert_ne!(state["done"], true, "{state}");
            std::thread::yield_now();
        }
    }

    /// Clicks a switch: the launcher answers with the value that the view itself declares.
    pub(super) fn toggle(&self, id: &str) {
        let view = serde_json::to_value(self.view()).unwrap();
        let switch =
            search(&view, &|found| found == id).unwrap_or_else(|| panic!("{id} is not on screen"));
        let next = if switch["checked"] == true {
            "off"
        } else {
            "on"
        };
        self.act(id, switch[next].as_str()).unwrap();
        let view = serde_json::to_value(self.view()).unwrap();
        assert_ne!(
            search(&view, &|found| found == id).unwrap()["checked"],
            switch["checked"]
        );
    }

    /// The capture tab as drawn for a state that needs a real recorder.
    pub(super) fn capture(&self, status: CaptureStatus) -> String {
        let (t, game) = (Text::new("pt-BR"), self.game());
        let mut screen = Screen::new(&self.service, &t, Some(&game));
        screen.status = status;
        let view = View {
            title: TITLE.into(),
            categories: vec![
                capture::category(&screen, &game),
                management::category(&screen),
            ],
            ..Default::default()
        };
        ui::validate(&view).unwrap();
        serde_json::to_string(&view.categories[0]).unwrap()
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        // The reader would otherwise write in the profile after it is removed.
        while self.service.native.clips.reading() {
            std::thread::yield_now();
        }
    }
}

/// Control whose id matches, at any depth.
fn search<'a>(value: &'a Value, matches: &dyn Fn(&str) -> bool) -> Option<&'a Value> {
    match value {
        Value::Object(fields) => match fields.get("id").and_then(Value::as_str) {
            Some(id) if matches(id) => Some(value),
            _ => fields.values().find_map(|value| search(value, matches)),
        },
        Value::Array(items) => items.iter().find_map(|value| search(value, matches)),
        _ => None,
    }
}

pub(super) fn ids(view: &View) -> Vec<&str> {
    view.categories.iter().map(|c| c.id.as_str()).collect()
}

pub(super) fn find<'a>(view: &'a View, id: &str) -> &'a Category {
    view.categories.iter().find(|c| c.id == id).unwrap()
}

pub(super) fn json(value: &impl serde::Serialize) -> String {
    serde_json::to_string(value).unwrap()
}

#[test]
fn a_missing_recorder_opens_the_only_required_step_and_continues_to_the_capture_tab() {
    let mut fixture = Fixture::new();
    for (ipc, title) in [(false, "Não instalado"), (true, "é antigo")] {
        // An installed recorder without remote controls is the outdated one.
        fixture.recorder(ipc, false);
        let view = fixture.view();
        assert_eq!(ids(&view)[..2], ["management", "capture"]);
        assert!(!find(&view, "capture").enabled);
        let management = json(find(&view, "management"));
        assert!(management.contains(title) && management.contains("runtime.download.primary"));
        assert!(view.select_category.is_none());
    }
    fixture
        .service
        .native
        .announce_download(Some(fixture.game().key));
    fixture.recorder(true, true);
    let view = fixture.view();
    assert_eq!(ids(&view)[0], "capture");
    assert_eq!(view.select_category.as_deref(), Some("capture"));
    assert!(fixture.view().select_category.is_none());

    fixture.context.game_id = None;
    fixture.context.app_id = None;
    let view = fixture.view();
    assert_eq!(ids(&view)[0], "management");
    assert!(!ids(&view).contains(&"capture"));
    assert!(json(find(&view, "management")).contains("abra um jogo"));
    assert!(fixture.act("capture.record.primary", None).is_err());
}

#[test]
fn opening_the_tab_prepares_the_game_without_losing_saved_choices() {
    let fixture = Fixture::new();
    let key = fixture.game().key;
    fixture.view();
    let created = saved_settings(&key).unwrap().unwrap();
    assert_eq!(created.replay_seconds, 30);
    assert_eq!(created.steam_app_id, "1145360");
    assert!(created.game_directory.ends_with("/game"));
    let mut custom = created;
    custom.replay_on_launch = true;
    custom.replay_seconds = 137;
    custom.method = "direct".into();
    custom.monitor = "DP-1".into();
    custom.game_directory = "/moved".into();
    fixture.service.prepare(&custom).unwrap();
    let view = json(&fixture.view());
    assert!(view.contains("últimos 2 min 17 s"));
    fixture.act("capture.quality", Some("high")).unwrap();
    let saved = saved_settings(&key).unwrap().unwrap();
    assert!(saved.replay_on_launch);
    assert_eq!(
        (saved.method.as_str(), saved.monitor.as_str()),
        ("direct", "DP-1")
    );
    assert_eq!(saved.replay_seconds, 137);
    assert!(saved.game_directory.ends_with("/game"));
    assert_eq!(saved.selection.resolution, "1920x1080");
}

#[test]
fn every_catalog_sentence_is_used() {
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut source = std::fs::read_to_string(folder.join("native.rs")).unwrap();
    for entry in std::fs::read_dir(folder.join("native")).unwrap().flatten() {
        if entry.path().is_file() && entry.file_name() != "tests.rs" {
            source += &std::fs::read_to_string(entry.path()).unwrap();
        }
    }
    let texts: std::collections::BTreeMap<String, String> =
        serde_json::from_str(include_str!("../../../ui/locales/en.json")).unwrap();
    let unused: Vec<_> = texts
        .keys()
        .filter(|key| {
            // Keys built from a prefix: the name of a tab, a choice, or the hint of a card.
            let base = key.strip_suffix("_hint").unwrap_or(key);
            let built = ["tab_", "quality_", "sound_", "level_", "detail_", "rate_"]
                .iter()
                .find_map(|prefix| base.strip_prefix(prefix));
            ![key.as_str(), base]
                .into_iter()
                .chain(built)
                .any(|key| source.contains(&format!("\"{key}\"")))
        })
        .collect();
    assert!(unused.is_empty(), "{unused:?}");
}
