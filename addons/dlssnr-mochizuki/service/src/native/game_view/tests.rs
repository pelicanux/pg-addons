use super::*;
use peligames_addon_kit::native_ui as ui;
use std::fs;

const V009: &str = "--model) CC_SMALL_FP8|CC_SMALL_FP8_EXPERIMENTAL|CC_SILVER_AARDWOLD|CC_SILVER_AARDWOLD_OPTIMIZED) ;;";
const V010: &str = "--model) CC_SMALL_FP8|CC_SMALL_FP8_OPTIMIZED|CC_SILVER_AARDWOLD|CC_SILVER_AARDWOLD_OPTIMIZED) ;;";
const V012: &str = "--optiscaler-dll) ;;\n--model) CC_SMALL_FP8|CC_SMALL_FP8_OPTIMIZED|CC_SILVER_AARDWOLD|CC_SILVER_AARDWOLD_OPTIMIZED) ;;";
const INI_009: &str = "[Network]\nOptimizedLayers = 3\n";
const INI_010: &str =
    "[CC_SILVER_AARDWOLD_OPTIMIZED]\nLayers = 3\n[CC_SMALL_FP8_OPTIMIZED]\nLayers = 0\n";
const INI_012: &str = "[NRControl]\nLayers = 0\n";

struct Fixture {
    root: PathBuf,
    service: Service,
    context: Context,
    text: Text,
}

impl Fixture {
    fn new(name: &str, script: &str, template: &str) -> Self {
        let root = std::env::temp_dir().join(format!(
            "peligames-mochi-view-{name}-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&root);
        for (file, content) in [
            ("install.sh", script),
            ("model-tools/extract_model.sh", ""),
            ("dlssnr-amd/dlssnr.bin", ""),
            ("dlssnr-amd/dlssnr-small.bin", ""),
            ("experimental/dlssnr-small-experimental.delta", ""),
            ("CC_SMALL_FP8_OPTIMIZED/CC_SMALL_FP8_OPTIMIZED.delta", ""),
            ("ini/dlssnr-amd-addon.ini", template),
        ] {
            let path = root.join("backend/rdna4/64").join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, content).unwrap();
        }
        let game = root.join("game");
        fs::create_dir(&game).unwrap();
        Self {
            root,
            service: Service::new().unwrap(),
            context: Context {
                language: "en".into(),
                directory: Some(game),
                ..Default::default()
            },
            text: Text::new("en"),
        }
    }

    fn select(&self, id: &str, value: &str) -> Result<Value, RpcError> {
        let root = self.root.join("backend");
        let context = self.context.clone();
        action(&self.service, root, context, &self.text, id, value.into())
    }

    fn controls(&self) -> Vec<Control> {
        let root = self.root.join("backend");
        categories(&self.service, &root, &self.text, &self.context)
            .unwrap()
            .into_iter()
            .flat_map(|tab| tab.sections)
            .flat_map(|section| section.controls)
            .collect()
    }

    /// Mark the game as having the mod installed with this configuration.
    fn install(&self, ini: &str) {
        for (file, content) in [
            ("dxgi.dll", "loader"),
            ("OptiScaler.ini", ""),
            ("OptiScaler/plugins/dlssnr-amd.asi", "plugin"),
            ("dlssnr-amd.ini", ini),
        ] {
            let path = self.root.join("game").join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, content).unwrap();
        }
    }

    fn finish(&self, started: Value) -> Value {
        for _ in 0..500 {
            let status = self.service.jobs.status(started["job"].as_u64().unwrap());
            let status = serde_json::to_value(status.unwrap()).unwrap();
            if status["done"] == true {
                return status;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        panic!("job did not finish");
    }

    /// Current value and choices of a control in any tab.
    fn control(&self, id: &str) -> Option<(String, Vec<String>)> {
        self.controls().iter().find_map(|control| {
            let Control::SettingRow { controls, .. } = control else {
                return None;
            };
            match &controls[0] {
                Control::SegmentedOptions {
                    id: found,
                    value,
                    choices,
                    ..
                } if found == id => Some((
                    value.clone(),
                    choices.iter().map(|choice| choice.label.clone()).collect(),
                )),
                Control::Select {
                    id: found,
                    value,
                    choices,
                    ..
                } if found == id => Some((
                    value.clone(),
                    choices.iter().map(|choice| choice.value.clone()).collect(),
                )),
                _ => None,
            }
        })
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

#[test]
fn networks_and_levels_follow_the_backend_generation() {
    let old = Fixture::new("009", V009, INI_009);
    let (value, labels) = old.control("game.network").unwrap();
    assert_eq!(value, "small");
    assert_eq!(labels, ["New", "Experimental", "Original", "Optimized"]);
    assert!(old.control("game.level").is_none());
    old.select("game.network", "optimized").unwrap();
    assert_eq!(old.control("game.level").unwrap().0, "3");
    assert!(old.select("game.network", "small-optimized").is_err());

    let middle = Fixture::new("010", V010, INI_010);
    let labels = middle.control("game.network").unwrap().1;
    assert_eq!(
        labels,
        ["New", "New, optimized", "Original", "Original, optimized"]
    );
    middle.select("game.network", "small-optimized").unwrap();
    let (level, levels) = middle.control("game.level").unwrap();
    assert_eq!((level.as_str(), levels.len()), ("0", 3));
    assert!(middle.select("game.level", "1").is_err());
    middle.select("game.level", "2").unwrap();
    assert_eq!(middle.control("game.level").unwrap().0, "2");
    // Each network has its own level.
    middle.select("game.network", "optimized").unwrap();
    assert_eq!(middle.control("game.level").unwrap().0, "3");

    let current = Fixture::new("012", V012, INI_012);
    assert_eq!(current.control("game.network").unwrap().1, labels);
    for network in ["small-optimized", "optimized"] {
        current.select("game.network", network).unwrap();
        assert_eq!(current.control("game.network").unwrap().0, network);
        assert!(current.control("game.level").is_none());
        assert!(current.select("game.level", "2").is_err());
    }
}

#[test]
fn a_saved_network_keeps_its_identity_after_a_backend_update() {
    for (saved, expected) in [
        ("CC_SMALL_FP8", "small"),
        ("CC_SMALL_FP8_EXPERIMENTAL", "small-optimized"),
        ("CC_SMALL_FP8_OPTIMIZED", "small-optimized"),
        ("CC_SILVER_AARDWOLD", "original"),
        ("CC_SILVER_AARDWOLD_INT4_MIXED", "optimized"),
        ("CC_SILVER_AARDWOLD_OPTIMIZED", "optimized"),
    ] {
        let fixture = Fixture::new("saved", V012, INI_012);
        fs::write(
            fixture.root.join("game/dlssnr-amd.ini"),
            format!("[Network]\nModel = {saved}\n"),
        )
        .unwrap();
        assert_eq!(fixture.control("game.network").unwrap().0, expected);
    }
}

#[test]
fn the_loader_name_appears_only_on_the_optiscaler_route_of_a_capable_backend() {
    let old = Fixture::new("loader-old", V010, INI_010);
    assert!(old.control("game.optiscaler-dll").is_none());
    assert!(old.select("game.optiscaler-dll", "winmm.dll").is_err());

    let current = Fixture::new("loader", V012, INI_012);
    let (value, names) = current.control("game.optiscaler-dll").unwrap();
    assert_eq!((value.as_str(), names.len()), ("dxgi.dll", 7));
    assert!(current.select("game.optiscaler-dll", "evil.dll").is_err());
    current.select("game.optiscaler-dll", "winmm.dll").unwrap();
    assert_eq!(
        current.control("game.optiscaler-dll").unwrap().0,
        "winmm.dll"
    );
    current.select("game.route", "reshade").unwrap();
    assert!(current.control("game.optiscaler-dll").is_none());
}

#[test]
fn packed_logs_stay_in_the_managed_folder_and_the_screen_shows_where() {
    let script = format!(
        "[[ $2 == logs ]] && {{ echo x > \"$HOME/dlssnr-amd-logs-1.tar.gz\"; exit; }} # logs)\n{V012}"
    );
    let fixture = Fixture::new("logs", &script, INI_012);
    let shown = |fixture: &Fixture| serde_json::to_string(&fixture.controls()).unwrap();
    assert!(!shown(&fixture).contains(logs::COLLECT));
    assert!(fixture.select(logs::COLLECT, "").is_err());

    fixture.install(INI_012);
    assert!(shown(&fixture).contains(logs::COLLECT));
    let status = fixture.finish(fixture.select(logs::COLLECT, "").unwrap());
    assert!(status["error"].is_null(), "{status}");
    let folder = fixture.root.join("backend/logs");
    let saved = fs::read_dir(&folder)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .find(|path| path.to_string_lossy().ends_with(".tar.gz"))
        .unwrap();
    let screen = shown(&fixture);
    assert!(screen.contains(saved.to_str().unwrap()));
    assert!(fixture.controls().iter().any(|control| matches!(
        control,
        Control::SettingRow { controls, .. } if controls.iter().any(|control| matches!(
            control,
            Control::FolderButton { path, .. } if *path == folder
        ))
    )));
}

#[test]
fn nr_control_settings_change_in_the_installed_game() {
    let fixture = Fixture::new("tuning", V012, INI_012);
    let ini = "[Inspect]\nCompare=0\n[Network]\nResidency=auto\nOSD=switch\nMemory Guard=0\nHistory Precision=16\n[HudFix]\nMode=off\n[Layer1]\nProcessing=renodx\n";
    assert!(fixture.select("game.tuning.anti-latency", "true").is_err());
    fixture.install(ini);
    let texts = fixture.root.join("game/dlssnr-amd/lang/English.txt");
    fs::create_dir_all(texts.parent().unwrap()).unwrap();
    fs::write(
        texts,
        [
            "[AntiLatency] Enabled",
            "NRFrameReuse",
            "NRFrameReuseMode",
            "NRFrameReuseFrames",
            "NRFrameReusePacing",
        ]
        .map(|name| format!("msgid \"{name}. Text\"\n"))
        .concat(),
    )
    .unwrap();
    let change = |id: &str, value: &str| {
        let started = fixture.select(&format!("game.tuning.{id}"), value).unwrap();
        let status = fixture.finish(started);
        assert!(status["error"].is_null(), "{status}");
    };
    let shown = |id: &str| {
        serde_json::to_string(&fixture.controls())
            .unwrap()
            .contains(&format!("\"game.tuning.{id}\""))
    };

    assert!(shown("frame-reuse") && !shown("frame-reuse-mode"));
    change("frame-reuse", "true");
    assert!(shown("frame-reuse-mode") && !shown("frame-reuse-frames"));
    change("frame-reuse-mode", "2");
    assert!(shown("frame-reuse-frames") && shown("frame-reuse-pacing"));
    change("anti-latency", "true");
    change("residency", "minimal");
    let saved = fs::read_to_string(fixture.root.join("game/dlssnr-amd.ini")).unwrap();
    let compact = saved.replace(' ', "");
    for line in [
        "NRFrameReuse=1",
        "NRFrameReuseMode=2",
        "Residency=minimal",
        "[AntiLatency]\nEnabled=1",
    ] {
        assert!(compact.contains(line), "{line}: {saved}");
    }
    assert!(fixture.select("game.tuning.unknown", "1").is_err());
    // Every title, hint and choice has a text in both languages.
    for language in ["en", "pt-BR"] {
        let context = Context {
            language: language.into(),
            ..fixture.context.clone()
        };
        let root = fixture.root.join("backend");
        let tabs = categories(&fixture.service, &root, &Text::new(language), &context).unwrap();
        assert!(!serde_json::to_string(&tabs).unwrap().contains("\"tuning_"));
        ui::validate(&ui::View {
            categories: tabs,
            ..Default::default()
        })
        .unwrap();
    }
}
