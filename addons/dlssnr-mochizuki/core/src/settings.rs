use crate::{quality::OptimizedNetwork, tuning};
use peligames_mod_config::{write_atomic as write_settings, DirectoryLock};
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
};
static SETTINGS_WRITE: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn enabled_in_ini(text: &str) -> Option<bool> {
    bool_in_section(text, "DlssNr", "Enabled")
}
fn bool_in_section(text: &str, target: &str, option: &str) -> Option<bool> {
    let mut section = false;
    let mut result = None;
    for line in text.lines() {
        let line = line.split([';', '#']).next().unwrap_or("").trim();
        if line.starts_with('[') {
            section = line
                .trim_matches(['[', ']'])
                .trim()
                .eq_ignore_ascii_case(target);
        } else if section {
            if let Some((key, value)) = line.split_once('=') {
                if key.trim().eq_ignore_ascii_case(option) {
                    result = match value.trim().to_ascii_lowercase().as_str() {
                        "true" | "1" | "yes" => Some(true),
                        "false" | "0" | "no" => Some(false),
                        _ => None,
                    };
                }
            }
        }
    }
    result
}

fn with_enabled(text: &str, enabled: bool) -> String {
    with_section_bool(text, "DlssNr", "Enabled", enabled, false)
}
fn with_section_bool(
    text: &str,
    target: &str,
    option: &str,
    enabled: bool,
    numeric: bool,
) -> String {
    let newline = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let setting = format!(
        "{option}={}",
        if numeric {
            if enabled {
                "1"
            } else {
                "0"
            }
        } else if enabled {
            "true"
        } else {
            "false"
        }
    );
    let mut lines = Vec::new();
    let mut section = false;
    let mut written = false;
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') {
            if section && !written {
                lines.push(setting.clone());
                written = true;
            }
            section = trimmed
                .trim_matches(['[', ']'])
                .trim()
                .eq_ignore_ascii_case(target);
        }
        if section
            && trimmed
                .split_once('=')
                .map(|(key, _)| key.trim().eq_ignore_ascii_case(option))
                .unwrap_or(false)
        {
            if !written {
                lines.push(setting.clone());
                written = true;
            }
        } else {
            lines.push(line.to_string());
        }
    }
    if !written {
        if !section {
            lines.push(format!("[{target}]"));
        }
        lines.push(setting);
    }
    lines.join(newline) + newline
}

const FEED: &str = "DLSS5_Feed@DLSS5_Feed.fx";

fn is_feed(value: &str) -> bool {
    value
        .trim()
        .split('@')
        .next()
        .unwrap_or("")
        .eq_ignore_ascii_case("DLSS5_Feed")
}

fn techniques_in_preset(text: &str) -> Option<&str> {
    // Techniques belongs to the global section; shader sections may have unrelated keys.
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            break;
        }
        if let Some((key, value)) = line.split_once('=') {
            if key.trim().eq_ignore_ascii_case("Techniques") {
                return Some(value.trim());
            }
        }
    }
    None
}

fn with_feed(text: &str, enabled: bool) -> String {
    let newline = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut techniques: Vec<&str> = techniques_in_preset(text)
        .unwrap_or("")
        .split(',')
        .map(str::trim)
        .filter(|name| !name.is_empty() && !is_feed(name))
        .collect();
    if enabled {
        techniques.push(FEED);
    }
    let setting = format!("Techniques={}", techniques.join(","));
    let mut result = Vec::new();
    let mut global = true;
    let mut written = false;
    for line in text.lines() {
        if line.trim().starts_with('[') {
            if !written {
                result.push(setting.clone());
                written = true;
            }
            global = false;
        }
        if global
            && line
                .split_once('=')
                .map(|(key, _)| key.trim().eq_ignore_ascii_case("Techniques"))
                .unwrap_or(false)
        {
            if !written {
                result.push(setting.clone());
                written = true;
            }
        } else {
            result.push(line.to_string());
        }
    }
    if !written {
        result.push(setting);
    }
    result.join(newline) + newline
}

fn settings_path(game_dir: &Path) -> Result<PathBuf, String> {
    let root = crate::detection::installed_directory(game_dir)
        .ok_or("Neural Rendering is not installed in this game")?;
    let optiscaler = root.join("OptiScaler.ini");
    if optiscaler.is_file() {
        return Ok(optiscaler);
    }
    let config = read_file(&root.join("ReShade.ini"))?;
    let mut in_general = false;
    for line in config.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_general = line.eq_ignore_ascii_case("[GENERAL]");
        } else if in_general {
            if let Some((key, value)) = line.split_once('=') {
                if key.trim().eq_ignore_ascii_case("PresetPath") {
                    let value = value.trim().trim_matches('"').replace('\\', "/");
                    let relative = Path::new(&value);
                    if relative.is_absolute()
                        || relative
                            .components()
                            .any(|c| matches!(c, std::path::Component::ParentDir))
                    {
                        return Err(
                            "ReShade preset must be located inside the game directory".into()
                        );
                    }
                    return Ok(root.join(relative));
                }
            }
        }
    }
    Ok(root.join("ReShadePreset.ini"))
}
fn lumenite_in_ini(text: &str) -> bool {
    let mut section = false;
    let mut enabled = false;
    for line in text.lines() {
        let line = line.split([';', '#']).next().unwrap_or("").trim();
        if line.starts_with('[') {
            section = line
                .trim_matches(['[', ']'])
                .trim()
                .eq_ignore_ascii_case("DlssNr");
        } else if section {
            if let Some((key, value)) = line.split_once('=') {
                if key.trim().eq_ignore_ascii_case("MotionVectors") {
                    enabled = value.trim().eq_ignore_ascii_case("lumenite");
                }
            }
        }
    }
    enabled
}
pub fn lumenite_selected(game_dir: &Path) -> Result<bool, String> {
    Ok(lumenite_in_ini(&read_file(
        &game_dir.join("dlssnr-amd.ini"),
    )?))
}
pub fn read_file(path: &Path) -> Result<String, String> {
    match fs::File::open(path) {
        Ok(file) => {
            if file.metadata().map_err(|e| e.to_string())?.len() > 1024 * 1024 {
                return Err("Configuration file is too large".into());
            }
            let mut text = String::new();
            file.take(1024 * 1024)
                .read_to_string(&mut text)
                .map_err(|e| e.to_string())?;
            Ok(text)
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(error) => Err(error.to_string()),
    }
}

#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub struct NeuralSettings {
    pub enabled: bool,
    pub renodx: bool,
}

pub fn get_settings(game_dir: &Path) -> Result<NeuralSettings, String> {
    let root = crate::detection::installed_directory(game_dir)
        .ok_or("Neural Rendering is not installed in this game")?;
    let backend_text = read_file(&root.join("dlssnr-amd.ini"))?;
    if crate::neural_config::supported(&backend_text) {
        let sections = crate::neural_config::sections(&backend_text);
        let layers = crate::neural_config::layers(&sections);
        if let Some(first) = layers.first() {
            return Ok(NeuralSettings {
                enabled: crate::neural_config::flag(
                    crate::neural_config::get(&sections, "RenoDX", "NeuralUplift"),
                    true,
                ),
                renodx: crate::neural_config::get(&sections, first, "Processing")
                    .is_none_or(|v| v.eq_ignore_ascii_case("renodx")),
            });
        }
        let plugin = root.join("OptiScaler/plugins/dlssnr-amd.asi").is_file();
        let renodx = crate::neural_config::flag(
            crate::neural_config::get(&sections, "RenoDX", "Enabled"),
            plugin,
        );
        return Ok(NeuralSettings {
            enabled: !renodx
                || crate::neural_config::flag(
                    crate::neural_config::get(&sections, "RenoDX", "NeuralUplift"),
                    true,
                ),
            renodx,
        });
    }
    let renodx = bool_in_section(&backend_text, "RenoDX", "Enabled").unwrap_or(false);
    let enabled = if renodx {
        bool_in_section(&backend_text, "RenoDX", "NeuralUplift").unwrap_or(true)
    } else {
        let path = settings_path(game_dir)?;
        let text = read_file(&path)?;
        if path == root.join("OptiScaler.ini") {
            enabled_in_ini(&text).unwrap_or(false)
        } else {
            enabled_in_ini(&backend_text).unwrap_or(true)
                && techniques_in_preset(&text)
                    .map(|list| list.split(',').any(is_feed))
                    .unwrap_or(false)
        }
    };
    Ok(NeuralSettings { enabled, renodx })
}

pub fn set_options(game_dir: &Path, enabled: bool, renodx: Option<bool>) -> Result<(), String> {
    let _write = SETTINGS_WRITE.lock().map_err(|e| e.to_string())?;
    let root = crate::detection::installed_directory(game_dir)
        .ok_or("Neural Rendering is not installed in this game")?;
    let _directory = DirectoryLock::acquire(&root.canonicalize().map_err(|e| e.to_string())?)?;
    let backend = root.join("dlssnr-amd.ini");
    let backend_text = read_file(&backend)?;
    if crate::neural_config::supported(&backend_text) {
        let plugin = root.join("OptiScaler/plugins/dlssnr-amd.asi").is_file();
        return write_settings(
            &backend,
            &crate::neural_config::startup(&backend_text, plugin, enabled, renodx),
        );
    }
    let path = settings_path(game_dir)?;
    let canonical_root = root.canonicalize().map_err(|e| e.to_string())?;
    let canonical_parent = path
        .parent()
        .ok_or("Invalid configuration path")?
        .canonicalize()
        .map_err(|e| e.to_string())?;
    if !canonical_parent.starts_with(&canonical_root) {
        return Err("Redirected configuration directories are not supported".into());
    }
    let text = read_file(&path)?;
    let backend_text = read_file(&backend)?;
    let optiscaler = path == root.join("OptiScaler.ini");
    if !optiscaler && !path.is_file() {
        return Err("ReShade preset was not found".into());
    }
    // Keep both routes ready for the next run, including after a RenoDX mode change.
    // In RenoDX mode OptiScaler's NR switch is ignored; NeuralUplift owns NR.
    let mode = renodx
        .unwrap_or_else(|| bool_in_section(&backend_text, "RenoDX", "Enabled").unwrap_or(false));
    let mut updated_backend =
        with_section_bool(&backend_text, "RenoDX", "NeuralUplift", enabled, true);
    if renodx.is_some() {
        updated_backend = with_section_bool(&updated_backend, "RenoDX", "Enabled", mode, true);
    }
    // On ReShade, the preset owns classic startup visibility. Disabling the
    // add-on as well would prevent its effect-list checkbox from enabling NR.
    updated_backend = with_enabled(&updated_backend, true);
    let updated = if optiscaler {
        with_enabled(&text, enabled)
    } else {
        with_feed(&text, enabled || mode)
    };
    // Reject redirected files before writing either configuration.
    for target in [&path, &backend] {
        if fs::symlink_metadata(target)
            .map(|meta| meta.file_type().is_symlink())
            .unwrap_or(false)
        {
            return Err("Redirected configuration files are not supported".into());
        }
    }
    write_settings(&path, &updated)?;
    write_settings(&backend, &updated_backend)?;
    let actual = get_settings(game_dir)?;
    if actual
        != (NeuralSettings {
            enabled,
            renodx: mode,
        })
    {
        return Err("Neural Rendering configuration could not be confirmed".into());
    }
    Ok(())
}

pub fn set_enabled(game_dir: &Path, enabled: bool) -> Result<(), String> {
    set_options(game_dir, enabled, None)
}
pub fn set_optimized_layers(
    game_dir: &Path,
    network: OptimizedNetwork,
    level: u8,
) -> Result<(), String> {
    edit(game_dir, |_, text| {
        crate::quality::write(text, network, level)
    })
}
/// Change one NR Control setting of the installed game.
pub fn set_tuning(game_dir: &Path, id: &str, value: &str) -> Result<(), String> {
    edit(game_dir, |root, text| {
        tuning::write(text, &menu_texts(root), id, value)
    })
}
/// The NR Control settings the installed version has.
pub fn tuning(game_dir: &Path) -> Vec<tuning::Setting> {
    crate::detection::installed_directory(game_dir)
        .and_then(|root| {
            let text = read_file(&root.join("dlssnr-amd.ini")).ok()?;
            let plugin = root.join("OptiScaler/plugins/dlssnr-amd.asi").is_file();
            crate::neural_config::supported(&text)
                .then(|| tuning::read(&text, &menu_texts(&root), plugin))
        })
        .unwrap_or_default()
}
/// The menu catalogue installed with the mod; empty before versions with one.
fn menu_texts(root: &Path) -> String {
    read_file(&root.join("dlssnr-amd/lang/English.txt")).unwrap_or_default()
}
/// Rewrite the game's dlssnr-amd.ini under the settings locks.
fn edit(
    game_dir: &Path,
    change: impl FnOnce(&Path, &str) -> Result<String, String>,
) -> Result<(), String> {
    let _write = SETTINGS_WRITE.lock().map_err(|error| error.to_string())?;
    let root = crate::detection::installed_directory(game_dir)
        .ok_or("Neural Rendering is not installed in this game")?;
    let _directory = DirectoryLock::acquire(&root.canonicalize().map_err(|e| e.to_string())?)?;
    let path = root.join("dlssnr-amd.ini");
    let original = read_file(&path)?;
    write_settings(&path, &change(&root, &original)?)
}

#[cfg(test)]
mod lumenite_tests {
    use super::*;
    #[test]
    fn installed_motion_vector_choice_is_read_only_from_dlssnr_section() {
        assert!(!lumenite_in_ini(""));
        assert!(lumenite_in_ini(
            "[DlssNr]\n MotionVectors = Lumenite ; selected\n[Network]\nMotionVectors=vort"
        ));
        assert!(!lumenite_in_ini(
            ";MotionVectors=lumenite\n[Network]\nMotionVectors=lumenite"
        ));
        assert!(!lumenite_in_ini(
            "[DlssNr]\nMotionVectors=lumenite\nMotionVectors=vort"
        ));
    }
}

#[cfg(test)]
mod startup_mode_tests {
    use super::*;
    #[test]
    fn renodx_startup_preserves_the_mode_and_other_sections() {
        let original = "[DlssNr]\r\nEnabled=true\r\n[RenoDX]\r\nEnabled = 1\r\nNeuralUplift = 1\r\nNRIntensity=0.8\r\n";
        let disabled = with_section_bool(original, "RenoDX", "NeuralUplift", false, true);
        assert_eq!(bool_in_section(&disabled, "RenoDX", "Enabled"), Some(true));
        assert_eq!(
            bool_in_section(&disabled, "RenoDX", "NeuralUplift"),
            Some(false)
        );
        assert_eq!(enabled_in_ini(&disabled), Some(true));
        assert!(disabled.contains("NRIntensity=0.8\r\n"));
        let enabled = with_section_bool(&disabled, "RenoDX", "NeuralUplift", true, true);
        assert_eq!(
            bool_in_section(&enabled, "RenoDX", "NeuralUplift"),
            Some(true)
        );
    }
    #[test]
    fn legacy_and_feed_toggles_remain_independent() {
        let ini = "[DlssNr]\nEnabled=true\n[RenoDX]\nEnabled=0\n";
        let disabled = with_enabled(ini, false);
        assert_eq!(enabled_in_ini(&disabled), Some(false));
        assert_eq!(bool_in_section(&disabled, "RenoDX", "Enabled"), Some(false));
        let preset = "Techniques=Lumenite_Kernel@lumenite_Kernel.fx,DLSS5_Feed@DLSS5_Feed.fx\n";
        let disabled = with_feed(preset, false);
        assert!(!techniques_in_preset(&disabled)
            .unwrap()
            .split(',')
            .any(is_feed));
        assert!(disabled.contains("Lumenite_Kernel@lumenite_Kernel.fx"));
        assert!(techniques_in_preset(&with_feed(&disabled, true))
            .unwrap()
            .split(',')
            .any(is_feed));
    }
}

#[cfg(test)]
mod saved_options_tests {
    use super::*;
    fn saved_level(text: &str) -> Option<u8> {
        crate::quality::read(text, OptimizedNetwork::Original).map(|quality| quality.level)
    }
    struct Fixture(PathBuf);
    impl Fixture {
        fn new(opti: bool) -> Self {
            let root =
                std::env::temp_dir().join(format!("peligames-neural-{}", uuid::Uuid::new_v4()));
            fs::create_dir(&root).unwrap();
            // Detection needs the proxy DLL and, for ReShade, the add-on, as in a real installation.
            fs::write(root.join("dxgi.dll"), b"MZ").unwrap();
            if !opti {
                fs::write(root.join("dlssnr_amd.addon64"), b"MZ").unwrap();
            }
            fs::write(root.join("dlssnr-amd.ini"),"[DlssNr]\r\nEnabled=true\r\n[RenoDX]\r\nEnabled=1\r\nNeuralUplift=1\r\nNRIntensity=0.7\r\n[Network]\r\nModel=custom\r\n").unwrap();
            if opti {
                fs::write(
                    root.join("OptiScaler.ini"),
                    "[DlssNr]\nEnabled=true\nIntensity=0.6\n",
                )
                .unwrap();
            } else {
                fs::write(
                    root.join("ReShade.ini"),
                    "[GENERAL]\nPresetPath=ReShadePreset.ini\n",
                )
                .unwrap();
                fs::write(
                    root.join("ReShadePreset.ini"),
                    format!("Techniques=Lumenite_Kernel@lumenite_Kernel.fx,{FEED}\n"),
                )
                .unwrap();
            }
            Self(root)
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    #[test]
    fn optimized_levels_save_without_reinstallation_and_preserve_other_options() {
        for opti in [true, false] {
            let f = Fixture::new(opti);
            let config = f.0.join("dlssnr-amd.ini");
            let before = read_file(&config).unwrap().replace(
                "Model=custom",
                "Model=CC_SILVER_AARDWOLD_OPTIMIZED\r\nOptimizedLayers=3",
            );
            fs::write(&config, &before).unwrap();
            let other = Fixture::new(opti);
            let other_before = read_file(&other.0.join("dlssnr-amd.ini")).unwrap();
            let loader = fs::read(f.0.join("dxgi.dll")).unwrap();
            for level in 0..=3 {
                set_optimized_layers(&f.0, OptimizedNetwork::Original, level).unwrap();
                let current = read_file(&config).unwrap();
                assert_eq!(saved_level(&current), Some(level));
                assert_eq!(
                    get_settings(&f.0).unwrap(),
                    NeuralSettings {
                        enabled: true,
                        renodx: true
                    }
                );
                assert!(current.contains("Model=CC_SILVER_AARDWOLD_OPTIMIZED"));
                assert!(current.contains("NRIntensity=0.7\r\n"));
            }
            assert_eq!(fs::read(f.0.join("dxgi.dll")).unwrap(), loader);
            assert_eq!(
                read_file(&other.0.join("dlssnr-amd.ini")).unwrap(),
                other_before
            );
            let confirmed = read_file(&config).unwrap();
            assert!(set_optimized_layers(&f.0, OptimizedNetwork::Original, 4).is_err());
            assert_eq!(read_file(&config).unwrap(), confirmed);
            assert!(set_optimized_layers(&other.0, OptimizedNetwork::Original, 1).is_err());
            assert_eq!(
                read_file(&other.0.join("dlssnr-amd.ini")).unwrap(),
                other_before
            );
            set_enabled(&f.0, false).unwrap();
            assert_eq!(saved_level(&read_file(&config).unwrap()), Some(3));
        }
    }
    #[cfg(unix)]
    #[test]
    fn optimized_level_rejects_redirected_ini_without_modifying_its_target() {
        let f = Fixture::new(true);
        let target = f.0.join("original.ini");
        fs::write(
            &target,
            "[Network]\nModel=CC_SILVER_AARDWOLD_OPTIMIZED\nOptimizedLayers=3\n",
        )
        .unwrap();
        let before = fs::read(&target).unwrap();
        fs::remove_file(f.0.join("dlssnr-amd.ini")).unwrap();
        std::os::unix::fs::symlink(&target, f.0.join("dlssnr-amd.ini")).unwrap();
        assert!(set_optimized_layers(&f.0, OptimizedNetwork::Original, 0).is_err());
        assert_eq!(fs::read(&target).unwrap(), before);
    }

    #[test]
    fn switches_persist_across_reload_and_mode_changes_on_both_routes() {
        for opti in [true, false] {
            let f = Fixture::new(opti);
            assert_eq!(
                get_settings(&f.0).unwrap(),
                NeuralSettings {
                    enabled: true,
                    renodx: true
                }
            );
            for (enabled, renodx) in [
                (false, true),
                (false, false),
                (true, false),
                (true, true),
                (false, true),
                (false, false),
            ] {
                set_options(&f.0, enabled, Some(renodx)).unwrap();
                assert_eq!(
                    get_settings(&f.0).unwrap(),
                    NeuralSettings { enabled, renodx }
                );
                let backend = read_file(&f.0.join("dlssnr-amd.ini")).unwrap();
                assert_eq!(bool_in_section(&backend, "RenoDX", "Enabled"), Some(renodx));
                assert_eq!(
                    bool_in_section(&backend, "RenoDX", "NeuralUplift"),
                    Some(enabled)
                );
                assert!(backend.contains("NRIntensity=0.7\r\n"));
                assert!(backend.contains("Model=custom\r\n"));
                if !opti {
                    assert!(read_file(&f.0.join("ReShadePreset.ini"))
                        .unwrap()
                        .contains("Lumenite_Kernel@lumenite_Kernel.fx"));
                }
            }
        }
    }
    #[test]
    fn classic_reshade_can_be_enabled_from_the_effect_list_after_starting_off() {
        let f = Fixture::new(false);
        set_options(&f.0, false, Some(false)).unwrap();
        let backend = read_file(&f.0.join("dlssnr-amd.ini")).unwrap();
        assert_eq!(enabled_in_ini(&backend), Some(true));
        assert!(!get_settings(&f.0).unwrap().enabled);
        // Simulate checking DLSS5_Feed in ReShade, without changing the add-on.
        let preset = f.0.join("ReShadePreset.ini");
        fs::write(&preset, with_feed(&read_file(&preset).unwrap(), true)).unwrap();
        assert!(get_settings(&f.0).unwrap().enabled);
        assert_eq!(read_file(&f.0.join("dlssnr-amd.ini")).unwrap(), backend);
    }
    #[test]
    fn renodx_startup_uses_neural_uplift_and_keeps_the_feeder_available() {
        let f = Fixture::new(false);
        set_options(&f.0, false, Some(true)).unwrap();
        let preset = read_file(&f.0.join("ReShadePreset.ini")).unwrap();
        assert!(techniques_in_preset(&preset)
            .unwrap()
            .split(',')
            .any(is_feed));
        assert!(!get_settings(&f.0).unwrap().enabled);
        assert_eq!(
            bool_in_section(
                &read_file(&f.0.join("dlssnr-amd.ini")).unwrap(),
                "RenoDX",
                "NeuralUplift"
            ),
            Some(false)
        );
    }
    #[test]
    fn plugin_startup_uses_the_nr_chain_without_rewriting_optiscaler() {
        let f = Fixture::new(true);
        let plugin = f.0.join("OptiScaler/plugins");
        fs::create_dir_all(&plugin).unwrap();
        fs::write(plugin.join("dlssnr-amd.asi"), b"MZ").unwrap();
        let original = read_file(&f.0.join("OptiScaler.ini")).unwrap();
        fs::write(f.0.join("dlssnr-amd.ini"),"[Network]\nModel=CC_SMALL_FP8_EXPERIMENTAL\n[Inspect]\nCompare=0\n[HudFix]\nMode=1\n[RenoDX]\nEnabled=1\nNRIntensity=0.7\n").unwrap();
        set_options(&f.0, false, Some(false)).unwrap();
        assert_eq!(
            get_settings(&f.0).unwrap(),
            NeuralSettings {
                enabled: false,
                renodx: false
            }
        );
        assert_eq!(read_file(&f.0.join("OptiScaler.ini")).unwrap(), original);
        let text = read_file(&f.0.join("dlssnr-amd.ini")).unwrap();
        assert!(text.contains("Model=CC_SMALL_FP8_EXPERIMENTAL"));
        assert!(text.contains("nrintensity = 0.7"));
    }
    #[test]
    fn installer_startup_preserves_the_selected_mode() {
        for opti in [true, false] {
            let f = Fixture::new(opti);
            set_enabled(&f.0, false).unwrap();
            assert_eq!(
                get_settings(&f.0).unwrap(),
                NeuralSettings {
                    enabled: false,
                    renodx: true
                }
            );
            set_options(&f.0, true, Some(false)).unwrap();
            set_enabled(&f.0, false).unwrap();
            assert_eq!(
                get_settings(&f.0).unwrap(),
                NeuralSettings {
                    enabled: false,
                    renodx: false
                }
            );
        }
    }
}
