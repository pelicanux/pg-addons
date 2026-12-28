//! What the add-on reads from synthetic packages shaped like each upstream generation.
use peligames_dlssnr_mochizuki::{
    game::{self, Action},
    quality::OptimizedNetwork,
};
use std::{
    fs,
    path::{Path, PathBuf},
};

struct Fixture(PathBuf);

impl Fixture {
    fn new(script: &str, template: &str, deltas: &[&str]) -> Self {
        let root = std::env::temp_dir().join(format!(
            "peligames-mochi-generation-{}",
            uuid::Uuid::new_v4()
        ));
        let fixture = Self(root);
        for (file, content) in [
            ("install.sh", script),
            ("model-tools/extract_model.sh", "fixture"),
            ("dlssnr-amd/dlssnr.bin", "fixture"),
            ("dlssnr-amd/dlssnr-small.bin", "fixture"),
            ("ini/dlssnr-amd-addon.ini", template),
        ] {
            write(&fixture.backend().join("rdna4/64").join(file), content);
        }
        for delta in deltas {
            write(&fixture.backend().join("rdna4/64").join(delta), "fixture");
        }
        fs::create_dir(fixture.game()).unwrap();
        fixture
    }

    fn backend(&self) -> PathBuf {
        self.0.join("backend")
    }

    fn game(&self) -> PathBuf {
        self.0.join("game")
    }

    fn install(&self, loader: &str, record: &str, ini: &str) {
        for (file, content) in [
            (loader, "loader"),
            ("vulkan-1.dll", "loader"),
            ("OptiScaler.ini", "[Menu]\n"),
            ("OptiScaler/plugins/dlssnr-amd.asi", "plugin"),
            ("dlssnr-amd-install.txt", record),
            ("dlssnr-amd.ini", ini),
        ] {
            write(&self.game().join(file), content);
        }
    }

    fn state(&self) -> game::State {
        game::inspect(&self.backend(), &self.game(), "64").unwrap()
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn write(path: &Path, content: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, content).unwrap();
}

const V008_1: &str = "--model) CC_SMALL_FP8|CC_SMALL_FP8_EXPERIMENTAL|CC_SILVER_AARDWOLD|CC_SILVER_AARDWOLD_INT4_MIXED) ;;\nplugins/dlssnr-amd.asi\n";
const V009: &str = "--model) CC_SMALL_FP8|CC_SMALL_FP8_EXPERIMENTAL|CC_SILVER_AARDWOLD|CC_SILVER_AARDWOLD_OPTIMIZED) ;;\nplugins/dlssnr-amd.asi\n";
const V010: &str = "--model) CC_SMALL_FP8|CC_SMALL_FP8_OPTIMIZED|CC_SILVER_AARDWOLD|CC_SILVER_AARDWOLD_OPTIMIZED) ;;\nplugins/dlssnr-amd.asi\n";
const V012: &str = "--optiscaler-dll) shift 2;;\n--model) CC_SMALL_FP8|CC_SMALL_FP8_OPTIMIZED|CC_SILVER_AARDWOLD|CC_SILVER_AARDWOLD_OPTIMIZED) ;;\nplugins/dlssnr-amd.asi\n";
const EXPERIMENTAL_DELTA: &str = "experimental/dlssnr-small-experimental.delta";
const SMALL_DELTA: &str = "CC_SMALL_FP8_OPTIMIZED/CC_SMALL_FP8_OPTIMIZED.delta";

const INI_009: &str = "[Network]\nModel = CC_SMALL_FP8\nOptimizedLayers = 3\n";
const INI_010: &str = "[Network]\nModel = CC_SMALL_FP8\n\n[CC_SILVER_AARDWOLD_OPTIMIZED]\nLayers = 3\n\n[CC_SMALL_FP8_OPTIMIZED]\nLayers = 0\n\n[NRControl]\nLayers = 0\n";
const INI_012: &str = "[Network]\nModel = CC_SMALL_FP8\n\n[NRControl]\nLayers = 0\n";

#[test]
fn each_backend_offers_only_its_own_choices() {
    // script, template, delta, experimental, new optimized, levels (original, new), loader names
    let cases = [
        (
            V008_1,
            "[Network]\nModel = CC_SMALL_FP8\n",
            EXPERIMENTAL_DELTA,
            true,
            false,
            (None, None),
            0,
        ),
        (
            V009,
            INI_009,
            EXPERIMENTAL_DELTA,
            true,
            false,
            (Some(3), None),
            0,
        ),
        (
            V010,
            INI_010,
            SMALL_DELTA,
            false,
            true,
            (Some(3), Some(0)),
            0,
        ),
        (V012, INI_012, SMALL_DELTA, false, true, (None, None), 7),
    ];
    for (script, template, delta, experimental, small_optimized, levels, names) in cases {
        let state = Fixture::new(script, template, &[delta]).state();
        assert!(state.unified_networks && state.mixed_int4 && state.original && state.small);
        assert_eq!(state.experimental, experimental);
        assert_eq!(state.small_optimized, small_optimized);
        assert_eq!(state.optimized, script != V008_1);
        assert_eq!(
            (
                state.quality.as_ref().map(|quality| quality.level),
                state.small_quality.as_ref().map(|quality| quality.level)
            ),
            levels
        );
        assert_eq!(state.optiscaler_dlls.len(), names);
        assert_eq!(state.optiscaler_dll, None);
    }
    // A package without the network's file must not offer it, as upstream does.
    assert!(!Fixture::new(V010, INI_010, &[]).state().small_optimized);
}

#[test]
fn an_optiscaler_installation_is_recognised_in_both_record_formats() {
    for (script, loader, record) in [
        (V009, "dxgi.dll", "dxgi.dll\nvulkan-1.dll\nOptiScaler/\n"),
        (
            V010,
            "dxgi.dll",
            "F dxgi.dll\nF vulkan-1.dll\nD OptiScaler\n",
        ),
        (
            V012,
            "winhttp.dll",
            "F winhttp.dll\nF vulkan-1.dll\nD OptiScaler\n",
        ),
    ] {
        let fixture = Fixture::new(script, INI_012, &[SMALL_DELTA]);
        fixture.install(loader, record, INI_012);
        let state = fixture.state();
        assert_eq!(state.route.as_deref(), Some("optiscaler"));
        assert_eq!(state.installation.installed_dll.as_deref(), Some(loader));
        assert_eq!(state.optiscaler_dll, Some(loader));
    }
}

#[test]
fn quality_changes_in_the_game_without_reinstalling() {
    let fixture = Fixture::new(V010, INI_010, &[SMALL_DELTA]);
    let change = |network, level| {
        game::mutate(
            &fixture.backend(),
            &fixture.game(),
            "64",
            Action::Optimized { level, network },
        )
    };
    fixture.install("dxgi.dll", "F dxgi.dll\n", INI_010);
    change(OptimizedNetwork::Small, 2).unwrap();
    change(OptimizedNetwork::Original, 1).unwrap();
    let state = fixture.state();
    let (original, small) = (state.quality.unwrap(), state.small_quality.unwrap());
    assert!(original.installed && small.installed);
    assert_eq!((original.level, small.level), (1, 2));
    assert_eq!(small.levels, [0, 2, 3]);

    fixture.install("dxgi.dll", "F dxgi.dll\n", INI_012);
    assert!(change(OptimizedNetwork::Original, 1).is_err());
}

#[test]
fn an_unknown_loader_name_stops_before_the_installer() {
    let fixture = Fixture::new(V012, INI_012, &[SMALL_DELTA]);
    let action = serde_json::from_value(serde_json::json!({
        "operation": "install", "route": "optiscaler", "shortcut": "Insert",
        "model": "small-optimized", "optiscaler_dll": "../dxgi.dll"
    }))
    .unwrap();
    let error = game::mutate(&fixture.backend(), &fixture.game(), "64", action).unwrap_err();
    assert_eq!(error, "Unsupported OptiScaler DLL name");
    assert!(!fixture.game().join("dlssnr-amd-install.txt").exists());
}
