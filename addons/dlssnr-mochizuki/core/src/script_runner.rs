use crate::{
    installer_package::{self, InstallerPackage},
    lumenite_cache::LumeniteCache,
    networks::{self, NeuralModel},
    neural_models, optiscaler_loader,
};
use std::fs;
use std::path::Path;

/// Route names of the backend's install.sh. Newer backends renamed the ReShade
/// routes (reshade → reshade-feeder, vulkan → reshade-feeder-vulkan,
/// dx9 → reshade-feeder-dx9) and refuse the old names; older ones only know
/// the old names. The launcher keeps its own names and passes the one the
/// installed backend understands.
const RENAMED_ROUTES: [(&str, &str); 3] = [
    ("reshade", "reshade-feeder"),
    ("vulkan", "reshade-feeder-vulkan"),
    ("dx9", "reshade-feeder-dx9"),
];
fn backend_route(script: &str, route: &str) -> String {
    let renamed = script.contains("reshade-feeder)");
    for (old, new) in RENAMED_ROUTES {
        if route == old || route == new {
            return if renamed { new } else { old }.to_string();
        }
    }
    route.to_string()
}

/// Optional installation parts. `None` leaves the backend's own default.
/// LumeniteFX is ReShade only; the loader name is OptiScaler only.
#[derive(Clone, Copy, Default)]
pub struct InstallExtras<'a> {
    pub int4: Option<bool>,
    pub renodx: Option<bool>,
    pub model: Option<NeuralModel>,
    pub lumenite: Option<bool>,
    pub optiscaler_dll: Option<&'static str>,
    /// Where a LumeniteFX download is kept for the next installations.
    pub lumenite_cache: Option<&'a LumeniteCache>,
}
pub fn nr_plugin(script: &str) -> bool {
    script.contains("plugins/dlssnr-amd.asi")
}
pub fn supports_lumenite(script: &str) -> bool {
    script.contains("--lumenite)") && script.contains("--no-lumenite)")
}

/// The install.sh arguments for `extras`, or why this backend cannot do them.
/// Older backends know RenoDX only as the route optiscaler-renodx.
fn extra_arguments(
    script: &str,
    route: &str,
    extras: InstallExtras<'_>,
) -> Result<(String, Vec<&'static str>), String> {
    let mut route = route.to_string();
    let mut arguments = Vec::new();
    if let Some(enabled) = extras.lumenite {
        let reshade = RENAMED_ROUTES
            .iter()
            .any(|(old, new)| route == *old || route == *new);
        if enabled && (!supports_lumenite(script) || !reshade) {
            return Err(
                "LumeniteFX exige um backend compatível e uma rota ReShade, Vulkan ou DX9.".into(),
            );
        }
        if supports_lumenite(script) && reshade {
            arguments.push(if enabled {
                "--lumenite"
            } else {
                "--no-lumenite"
            });
        }
    }
    if let Some(int4) = extras.int4.filter(|_| !networks::unified(script)) {
        if script.contains("--int4)") {
            arguments.push(if int4 { "--int4" } else { "--no-int4" });
        } else if int4 {
            return Err(
                "O backend baixado não tem int4 misto. Atualize o backend e tente de novo.".into(),
            );
        }
    }
    if let Some(renodx) = extras.renodx {
        if script.contains("--renodx)") {
            arguments.push(if renodx { "--renodx" } else { "--no-renodx" });
        } else if renodx && route == "optiscaler" && script.contains("optiscaler-renodx") {
            route = "optiscaler-renodx".into();
        } else if renodx {
            return Err("O backend baixado não tem o estilo RenoDX nesta rota. Atualize o backend e tente de novo.".into());
        }
    }
    if route == "optiscaler" {
        arguments.extend(optiscaler_loader::arguments(script, extras.optiscaler_dll)?);
    }
    Ok((route, arguments))
}

/// Executes a standalone installation by copying bundled resources to a temp directory.
pub fn execute_standalone_install(
    resource_path: &Path,
    game_dir: &str,
    route: &str,
    dll_path: Option<&String>,
    bin_path: Option<&String>,
    shortcut_key: &str,
    extras: InstallExtras<'_>,
) -> Result<String, String> {
    if route != "remove" && dll_path.is_some_and(|path| !Path::new(path).is_file()) {
        return Err("MODEL_BIN_NOT_FOUND".into());
    }

    let package = InstallerPackage::copy(resource_path)?;
    let script = &package.script;
    let installing = route != "remove";
    if installing {
        package.prepare_models(bin_path.map(Path::new))?;
        package.show_extraction_errors();
    }
    let (route, extra) = extra_arguments(script, &backend_route(script, route), extras)?;
    let mut cmd = installer_package::command(package.directory(), game_dir, &route);
    cmd.args(extra);
    if installing {
        let has = |identity| {
            neural_models::find(&package.models(), identity).is_some() || dll_path.is_some()
        };
        cmd.args(networks::arguments(
            script,
            extras.model,
            extras.int4 == Some(true),
            has(neural_models::SMALL),
            has(neural_models::ORIGINAL),
        )?);
    }
    let lumenite = extras
        .lumenite_cache
        .filter(|_| extras.lumenite == Some(true));
    let reused = lumenite.is_some_and(|cache| cache.offer(package.directory(), script));

    if let Some(dll) = dll_path {
        cmd.arg("--dll");
        cmd.arg(dll);
    }

    let out = cmd
        .output()
        .map_err(|e| format!("Failed to execute bash process: {}", e))?;
    let combined = format!(
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    // Known backend warnings that should be treated as fatal errors
    let combined_lower = combined.to_lowercase();
    if combined_lower.contains("will not load") || combined_lower.contains("incompatible") {
        return Err(format!("Aviso do Backend (Instalação Incompatível):\nO mod detectou um problema de compatibilidade (provavelmente você selecionou 64 bits para um jogo 32 bits, ou a rota selecionada não é suportada por este jogo).\n\nLog completo:\n{}", combined));
    }
    if !out.status.success() {
        return Err(format!(
            "Script Error (code: {:?}):\n{}",
            out.status.code(),
            combined
        ));
    }
    // Persist both validated models before the temporary package is deleted.
    if dll_path.is_some() {
        neural_models::cache(&package.models(), &resource_path.join("dlssnr-amd"))?;
    }
    let mut result = format!("Success:\n{combined}");
    if let Some(cache) = lumenite.filter(|_| !reused) {
        // The game is installed; a copy that cannot be saved only costs a download.
        if let Err(error) = cache.keep(package.directory(), script) {
            result.push_str(&format!("\nLumeniteFX: {error}"));
        }
    }
    if installing {
        let _ = inject_shortcut_key(game_dir, shortcut_key, &route);
    }
    Ok(result)
}

pub fn inject_shortcut_key_pub(
    game_dir: &str,
    shortcut_key: &str,
    route: &str,
) -> Result<(), String> {
    inject_shortcut_key(game_dir, shortcut_key, route)
}

fn inject_shortcut_key(game_dir: &str, shortcut_key: &str, route: &str) -> Result<(), String> {
    let (key_hex, key_dec) = match shortcut_key {
        "End" => ("0x23", "35"),
        "Home" => ("0x24", "36"),
        "Page Up" => ("0x21", "33"),
        "Page Down" => ("0x22", "34"),
        "Insert" => ("0x2D", "45"),
        "Delete" => ("0x2E", "46"),
        "F1" => ("0x70", "112"),
        "F2" => ("0x71", "113"),
        "F11" => ("0x7A", "122"),
        "F12" => ("0x7B", "123"),
        _ => ("0x2D", "45"), // Default to Insert
    };

    let ini_files: &[&str] = match route {
        "optiscaler" | "optiscaler-renodx" => &["nvngx.ini", "optiscaler.ini"],
        "reshade"
        | "vulkan"
        | "dx9"
        | "reshade-feeder"
        | "reshade-feeder-vulkan"
        | "reshade-feeder-dx9" => &["reshade.ini"],
        _ => return Err("Rota inválida para o atalho do menu.".into()),
    };
    let base_path = Path::new(game_dir);

    // Let's also check in common subdirectories where the exe might be (like /Binaries/Win64)
    // To keep it simple, we use a basic recursive search (up to 3 levels) to find these ini files
    for entry in walkdir::WalkDir::new(base_path)
        .max_depth(4)
        .into_iter()
        .filter_map(|e| e.ok())
    {
        let path = entry.path();
        if entry.file_type().is_file() {
            if let Some(file_name) = path.file_name().and_then(|n| n.to_str()) {
                let file_name_lower = file_name.to_lowercase();
                if ini_files.contains(&file_name_lower.as_str()) {
                    if let Ok(content) = fs::read_to_string(path) {
                        let mut lines: Vec<String> =
                            content.lines().map(|s| s.to_string()).collect();
                        let mut changed = false;

                        if file_name_lower == "reshade.ini" {
                            let mut has_input = false;
                            let mut has_keyoverlay = false;
                            for line in &lines {
                                if line.starts_with("[INPUT]") {
                                    has_input = true;
                                }
                                if line.starts_with("KeyOverlay=") {
                                    has_keyoverlay = true;
                                }
                            }

                            if !has_keyoverlay {
                                if has_input {
                                    if let Some(idx) =
                                        lines.iter().position(|l| l.starts_with("[INPUT]"))
                                    {
                                        lines.insert(
                                            idx + 1,
                                            format!("KeyOverlay={},0,0,0", key_dec),
                                        );
                                        changed = true;
                                    }
                                } else {
                                    lines.push(String::from("[INPUT]"));
                                    lines.push(format!("KeyOverlay={},0,0,0", key_dec));
                                    changed = true;
                                }
                            } else {
                                for line in &mut lines {
                                    if line.starts_with("KeyOverlay=") {
                                        *line = format!("KeyOverlay={},0,0,0", key_dec);
                                        changed = true;
                                        break;
                                    }
                                }
                            }
                        } else {
                            // optiscaler.ini or nvngx.ini
                            for line in &mut lines {
                                if line.starts_with("MenuKey=") {
                                    *line = format!("MenuKey={}", key_hex);
                                    changed = true;
                                } else if line.starts_with("KeyMenu=") {
                                    *line = format!("KeyMenu={}", key_hex);
                                    changed = true;
                                } else if line.starts_with("ShortcutKey=") {
                                    *line = format!("ShortcutKey={}", key_hex);
                                    changed = true;
                                }
                            }
                        }

                        if changed {
                            fs::write(path, lines.join("\n")).map_err(|error| {
                                format!("Não foi possível atualizar {}: {error}", path.display())
                            })?;
                        }
                    }
                }
            }
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{backend_route, extra_arguments, InstallExtras};
    const NEW: &str = "case \"$route\" in\n    reshade-feeder) kind=reshade;;\n    reshade-feeder-vulkan) kind=vulkan;;\n";
    const OLD: &str =
        "case \"$route\" in\n    reshade) kind=reshade;;\n    vulkan) kind=vulkan;;\n";
    #[test]
    fn routes_follow_the_installed_backend() {
        assert_eq!(backend_route(NEW, "reshade"), "reshade-feeder");
        assert_eq!(backend_route(NEW, "vulkan"), "reshade-feeder-vulkan");
        assert_eq!(backend_route(NEW, "dx9"), "reshade-feeder-dx9");
        assert_eq!(backend_route(OLD, "reshade-feeder"), "reshade");
        assert_eq!(backend_route(OLD, "reshade-feeder-dx9"), "dx9");
        for route in ["optiscaler", "remove"] {
            assert_eq!(backend_route(NEW, route), route);
            assert_eq!(backend_route(OLD, route), route);
        }
    }
    #[test]
    fn int4_and_renodx_follow_what_the_backend_knows() {
        let current = "--int4) int4=1;;\n--no-int4) int4=0;;\n--renodx) renodx=1;;\n--no-renodx) renodx=0;;\n";
        let both = InstallExtras {
            int4: Some(true),
            renodx: Some(true),
            ..Default::default()
        };
        assert_eq!(
            extra_arguments(current, "reshade-feeder", both).unwrap(),
            ("reshade-feeder".into(), vec!["--int4", "--renodx"])
        );
        let off = InstallExtras {
            int4: Some(false),
            renodx: Some(false),
            ..Default::default()
        };
        assert_eq!(
            extra_arguments(current, "optiscaler", off).unwrap().1,
            vec!["--no-int4", "--no-renodx"]
        );
        assert!(extra_arguments(current, "remove", InstallExtras::default())
            .unwrap()
            .1
            .is_empty());
        // Older backend: RenoDX only as the optiscaler-renodx route, no int4 flag.
        let older = "optiscaler|optiscaler-renodx) kind=optiscaler;;\n";
        let renodx = InstallExtras {
            int4: None,
            renodx: Some(true),
            ..Default::default()
        };
        assert_eq!(
            extra_arguments(older, "optiscaler", renodx).unwrap(),
            ("optiscaler-renodx".into(), vec![])
        );
        assert!(extra_arguments(older, "reshade", renodx).is_err());
        assert!(extra_arguments(
            older,
            "optiscaler",
            InstallExtras {
                int4: Some(true),
                renodx: None,
                ..Default::default()
            }
        )
        .is_err());
        assert!(
            extra_arguments(older, "optiscaler", off)
                .unwrap()
                .1
                .is_empty(),
            "desligado num backend antigo não muda nada"
        );
    }
    #[test]
    fn unified_backends_choose_int4_only_through_the_network() {
        let script = "--model) CC_SILVER_AARDWOLD_INT4_MIXED --int4) ;; --no-int4) ;; --renodx) ;;";
        for int4 in [false, true] {
            let extras = InstallExtras {
                int4: Some(int4),
                renodx: Some(true),
                ..Default::default()
            };
            assert_eq!(
                extra_arguments(script, "optiscaler", extras).unwrap().1,
                ["--renodx"]
            );
        }
    }
    #[test]
    fn loader_name_is_sent_only_on_the_optiscaler_route() {
        let script = "--optiscaler-dll) ;; --renodx) ;;";
        let extras = InstallExtras {
            optiscaler_dll: Some("winmm.dll"),
            ..Default::default()
        };
        assert_eq!(
            extra_arguments(script, "optiscaler", extras).unwrap().1,
            ["--optiscaler-dll", "winmm.dll"]
        );
        for route in ["reshade-feeder", "reshade-feeder-vulkan", "remove"] {
            assert!(extra_arguments(script, route, extras).unwrap().1.is_empty());
        }
        assert!(extra_arguments("old backend", "optiscaler", extras).is_err());
    }
    #[test]
    fn lumenite_requires_capability_and_a_reshade_route() {
        use super::{supports_lumenite, RENAMED_ROUTES};
        let script = "--lumenite) lumenite=1;; --no-lumenite) lumenite=0;;";
        assert!(supports_lumenite(script));
        assert!(!supports_lumenite("--lumenite)"));
        for (old, new) in RENAMED_ROUTES {
            for route in [old, new] {
                for enabled in [false, true] {
                    let extras = InstallExtras {
                        lumenite: Some(enabled),
                        ..Default::default()
                    };
                    assert_eq!(
                        extra_arguments(script, route, extras).unwrap().1,
                        [if enabled {
                            "--lumenite"
                        } else {
                            "--no-lumenite"
                        }]
                    );
                }
            }
        }
        let on = InstallExtras {
            lumenite: Some(true),
            ..Default::default()
        };
        for route in ["optiscaler", "optiscaler-renodx", "remove", "invalid"] {
            assert!(extra_arguments(script, route, on).is_err());
        }
        assert!(extra_arguments("old backend", "reshade", on).is_err());
        assert!(extra_arguments(
            "old backend",
            "reshade",
            InstallExtras {
                lumenite: Some(false),
                ..Default::default()
            }
        )
        .unwrap()
        .1
        .is_empty());
    }
    #[test]
    fn missing_model_does_not_start_installation_but_still_allows_removal() {
        use super::execute_standalone_install;
        let root = std::env::temp_dir().join(format!(
            "peligames-model-preflight-{}",
            uuid::Uuid::new_v4()
        ));
        let backend = root.join("backend");
        let game = root.join("game");
        std::fs::create_dir_all(backend.join("dlssnr-amd")).unwrap();
        std::fs::create_dir(&game).unwrap();
        std::fs::write(
            backend.join("install.sh"),
            "printf called > \"$1/backend-ran\"\n",
        )
        .unwrap();
        let game_path = game.to_string_lossy();
        let install = || {
            execute_standalone_install(
                &backend,
                &game_path,
                "optiscaler",
                None,
                None,
                "Insert",
                InstallExtras::default(),
            )
        };
        assert_eq!(install().unwrap_err(), "MODEL_BIN_NOT_FOUND");
        assert!(!game.join("backend-ran").exists());
        assert!(execute_standalone_install(
            &backend,
            &game_path,
            "remove",
            None,
            None,
            "Insert",
            InstallExtras::default()
        )
        .is_ok());
        assert!(game.join("backend-ran").exists());
        std::fs::remove_dir_all(root).unwrap();
    }
}

#[cfg(test)]
mod menu_shortcut_tests {
    use super::*;
    #[test]
    fn menu_keys_only_update_the_selected_component() {
        let root = std::env::temp_dir().join(format!("peligames-menu-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&root).unwrap();
        let opti = root.join("OptiScaler.ini");
        let nvngx = root.join("nvngx.ini");
        let reshade = root.join("ReShade.ini");
        let original_opti = "[Menu]\nMenuKey=0x2D\n";
        let original_reshade = "[INPUT]\nKeyOverlay=36,0,0,0\n";
        fs::write(&opti, original_opti).unwrap();
        fs::write(&nvngx, original_opti).unwrap();
        fs::write(&reshade, original_reshade).unwrap();
        let dir = root.to_str().unwrap();
        inject_shortcut_key(dir, "F1", "optiscaler").unwrap();
        assert!(fs::read_to_string(&opti).unwrap().contains("MenuKey=0x70"));
        assert_eq!(fs::read_to_string(&reshade).unwrap(), original_reshade);
        let saved_opti = fs::read(&opti).unwrap();
        let saved_nvngx = fs::read(&nvngx).unwrap();
        for route in [
            "reshade",
            "vulkan",
            "dx9",
            "reshade-feeder",
            "reshade-feeder-vulkan",
            "reshade-feeder-dx9",
        ] {
            fs::write(&reshade, original_reshade).unwrap();
            inject_shortcut_key(dir, "F12", route).unwrap();
            assert!(fs::read_to_string(&reshade)
                .unwrap()
                .contains("KeyOverlay=123,0,0,0"));
            assert_eq!(fs::read(&opti).unwrap(), saved_opti);
            assert_eq!(fs::read(&nvngx).unwrap(), saved_nvngx);
        }
        let before = fs::read(&reshade).unwrap();
        assert!(inject_shortcut_key(dir, "F2", "unknown").is_err());
        assert_eq!(fs::read(&reshade).unwrap(), before);
        fs::remove_dir_all(root).unwrap();
    }
}

/// Read the installed menu key. NR Control hotkeys are a separate upstream menu.
pub fn default_menu_shortcut(route: &str) -> &'static str {
    if route == "optiscaler" {
        "Insert"
    } else {
        "Home"
    }
}

pub fn menu_shortcut(directory: &Path, route: &str) -> Result<String, String> {
    let opti = route == "optiscaler";
    let default = default_menu_shortcut(route);
    for entry in walkdir::WalkDir::new(directory)
        .max_depth(1)
        .into_iter()
        .filter_map(Result::ok)
    {
        if !entry.file_type().is_file() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
        if !(if opti {
            name == "optiscaler.ini" || name == "nvngx.ini"
        } else {
            name == "reshade.ini"
        }) {
            continue;
        }
        let text = super::settings::read_file(entry.path())?;
        let sections = peligames_mod_config::ini::sections(&text);
        let value = if opti {
            sections.values().find_map(|s| {
                ["keymenu", "menukey", "shortcutkey"]
                    .into_iter()
                    .find_map(|key| s.get(key))
            })
        } else {
            sections.get("input").and_then(|s| s.get("keyoverlay"))
        };
        if let Some(value) = value {
            let value = value.split(',').next().unwrap_or("").trim();
            let number = if let Some(hex) = value
                .strip_prefix("0x")
                .or_else(|| value.strip_prefix("0X"))
            {
                u32::from_str_radix(hex, 16).ok()
            } else {
                value.parse().ok()
            };
            return Ok(match number {
                Some(0x21) => "Page Up".into(),
                Some(0x22) => "Page Down".into(),
                Some(0x23) => "End".into(),
                Some(0x24) => "Home".into(),
                Some(0x2d) => "Insert".into(),
                Some(0x2e) => "Delete".into(),
                Some(n @ 0x70..=0x7b) => format!("F{}", n - 0x6f),
                _ => default.into(),
            });
        }
    }
    Ok(default.into())
}
