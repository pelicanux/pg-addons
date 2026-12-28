//! Editable per-game options; arguments are passed directly, never through a shell.
use super::nexus_local::{NexusGame, Workspace};
use std::{collections::BTreeMap, path::Path, process::Command};

#[derive(Default)]
pub(super) struct Options {
    pub(super) args: Vec<String>,
    pub(super) env: BTreeMap<String, String>,
}
fn split_arguments(value: &str) -> Result<Vec<String>, String> {
    if value.len() > 4096 || value.chars().any(|c| c.is_control() && c != '\t') {
        return Err("Opções inválidas. Use até 4096 caracteres e confira as aspas.".into());
    }
    let mut args = Vec::new();
    let mut token = String::new();
    let mut quote = None;
    let mut escaped = false;
    let mut started = false;
    for c in value.chars() {
        if escaped {
            token.push(c);
            escaped = false;
            started = true;
        } else if c == '\\' && quote != Some('\'') {
            escaped = true;
            started = true;
        } else if let Some(q) = quote {
            if c == q {
                quote = None;
            } else {
                token.push(c);
            }
        } else if c == '\'' || c == '"' {
            quote = Some(c);
            started = true;
        } else if c.is_whitespace() {
            if started {
                args.push(std::mem::take(&mut token));
                started = false;
            }
        } else {
            token.push(c);
            started = true;
        }
    }
    if quote.is_some() || escaped {
        return Err("Feche as aspas das opções de inicialização.".into());
    }
    if started {
        args.push(token);
    }
    Ok(args)
}
pub(super) fn parse(value: &str) -> Result<Options, String> {
    let normalized = value.replace(['\n', '\r', '\t'], " ");
    let tokens = split_arguments(&normalized)?;
    let mut result = Options::default();
    let mut arguments = false;
    for token in tokens {
        if token == "%command%" && !arguments {
            arguments = true;
            continue;
        }
        if !arguments {
            if let Some((key, value)) = token.split_once('=') {
                if !key.is_empty()
                    && key.bytes().enumerate().all(|(i, c)| {
                        c == b'_' || c.is_ascii_alphabetic() || i > 0 && c.is_ascii_digit()
                    })
                {
                    result.env.insert(key.into(), value.into());
                    continue;
                }
            }
        }
        arguments = true;
        result.args.push(token);
    }
    Ok(result)
}
/// Shared syntax for editable launcher arguments and environment variables.
pub(crate) fn validate_custom(value: &str) -> Result<(), String> {
    split_arguments(value).map(|_| ())
}
pub(crate) fn apply_custom(command: &mut Command, value: &str) -> Result<(), String> {
    apply_options(command, parse(value)?, true);
    Ok(())
}
fn automatic(game: &NexusGame, visible: &Path) -> Options {
    let mut options = Options::default();
    if let Some(module) = super::nexus_deployment::definition(game) {
        options.args = module.launch_arguments.clone();
        let dlls = module
            .dll_overrides
            .iter()
            .filter(|item| {
                !(module.domain == "finalfantasy12"
                    && item.name == "dxgi"
                    && visible.join("x64/dinput8.dll").is_file())
                    && visible.join(&item.file).is_file()
            })
            .map(|item| format!("{}=n,b", item.name))
            .collect::<Vec<_>>();
        if !dlls.is_empty() {
            options
                .env
                .insert("WINEDLLOVERRIDES".into(), dlls.join(";"));
        }
    } else if game.platform == "native" && game.adapter == "valheim" {
        options.args = vec!["-logFile".into(), "-".into()];
    }
    options
}
fn quote(value: &str) -> String {
    format!("\"{}\"", value.replace('\\', "\\\\").replace('"', "\\\""))
}
pub(super) fn describe(options: &Options) -> String {
    options
        .env
        .iter()
        .map(|(key, value)| format!("{key}={}", quote(value)))
        .chain((!options.args.is_empty()).then(|| "%command%".to_string()))
        .chain(options.args.iter().map(|arg| quote(arg)))
        .collect::<Vec<_>>()
        .join(" ")
}
pub(super) fn without_saved_dll_overrides(value: &str) -> Result<Option<String>, String> {
    let mut options = parse(value)?;
    Ok(options.env.remove("WINEDLLOVERRIDES").map(|_| describe(&options)))
}
pub(super) fn apply(game: &NexusGame, command: &mut Command, visible: &Path) -> Result<(), String> {
    let defaults = automatic(game, visible);
    let mut options = match &game.launch_options {
        Some(value) => parse(value)?,
        None => automatic(game, visible),
    };
    // Editing arguments must not remove the DLLs required by installed loaders.
    if let Some(dlls) = defaults.env.get("WINEDLLOVERRIDES") {
        options
            .env
            .entry("WINEDLLOVERRIDES".into())
            .or_insert_with(|| dlls.clone());
    }
    apply_options(command, options, game.launch_options.is_some());
    Ok(())
}
pub(super) fn apply_tool(game: &NexusGame, command: &mut Command, visible: &Path) {
    let mut options = automatic(game, visible);
    options.args.clear();
    apply_options(command, options, false);
}
fn apply_options(command: &mut Command, options: Options, customized: bool) {
    command.args(options.args);
    let mut overrides = Command::new("options");
    for (key, value) in options.env {
        // Preserve inherited overrides for automatic mode; an edited value replaces them.
        if key == "WINEDLLOVERRIDES" && !customized {
            let current = std::env::var(&key).unwrap_or_default();
            overrides.env(
                key,
                if current.is_empty() {
                    value
                } else {
                    format!("{current};{value}")
                },
            );
        } else {
            overrides.env(key, value);
        }
    }
    crate::core::launch_environment::apply(command, &overrides);
}
#[derive(serde::Serialize)]
pub struct LaunchOptions {
    automatic: String,
    effective: String,
    customized: bool,
    dll_overrides: String,
}
pub async fn get_nexus_launch_options(game_id: String) -> Result<LaunchOptions, String> {
    crate::tauri::async_runtime::spawn_blocking(move || {
        let game = super::nexus_local::diagnostic_game(&game_id)?;
        let root = Path::new(game.game["directory"].as_str().unwrap_or(""));
        let profile = super::nexus_profile::profile(&game).ok();
        let visible = if game.deploy_method == super::nexus_deploy_methods::Method::Vfs {
            profile.as_deref().unwrap_or(root)
        } else {
            root
        };
        let mut defaults = automatic(&game, visible);
        let detected_dlls = defaults.env.remove("WINEDLLOVERRIDES").unwrap_or_default();
        let automatic = describe(&defaults);
        let mut effective = match &game.launch_options {
            Some(value) => parse(value)?,
            None => defaults,
        };
        let dll_overrides = effective
            .env
            .remove("WINEDLLOVERRIDES")
            .unwrap_or(detected_dlls);
        Ok(LaunchOptions {
            effective: describe(&effective),
            automatic,
            customized: game.launch_options.is_some(),
            dll_overrides,
        })
    })
    .await
    .map_err(|error| error.to_string())?
}
pub async fn configure_nexus_launch_options(
    game_id: String,
    options: Option<String>,
) -> Result<Workspace, String> {
    if let Some(value) = &options {
        if parse(value)?.env.contains_key("WINEDLLOVERRIDES") {
            return Err("Edite WINEDLLOVERRIDES em Prioridade das DLLs do Wine.".into());
        }
    }
    crate::tauri::async_runtime::spawn_blocking(move || {
        // Preserve overrides saved by the previous editor until automatic mode is restored.
        let options = if let Some(value) = options {
            let game = super::nexus_local::diagnostic_game(&game_id)?;
            let mut next = parse(&value)?;
            if let Some(previous) = game.launch_options.as_deref() {
                if let Some(dlls) = parse(previous)?.env.remove("WINEDLLOVERRIDES") {
                    next.env.insert("WINEDLLOVERRIDES".into(), dlls);
                }
            }
            Some(describe(&next))
        } else {
            None
        };
        super::nexus_local::save_launch_options(&game_id, options)
    })
    .await
    .map_err(|error| error.to_string())?
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn custom_launch_options_validate_and_apply_without_shell() {
        let line = "MANGOHUD=1 %command% -windowed \"two words\"";
        validate_custom(line).unwrap();
        let mut command = Command::new("/bin/echo");
        command.arg("game.exe");
        apply_custom(&mut command, line).unwrap();
        assert_eq!(command.get_args().map(|v| v.to_string_lossy().into_owned()).collect::<Vec<_>>(), ["game.exe", "-windowed", "two words"]);
        assert!(command.get_envs().any(|(key, value)| key == "MANGOHUD" && value == Some(std::ffi::OsStr::new("1"))));
        assert!(validate_custom("--name \"unclosed").is_err());
    }
    #[test]
    fn preserves_quoted_arguments_and_environment_without_shell() {
        let options = parse("WINEDLLOVERRIDES=\"winhttp=n,b;version=n,b\" %command% --name \"two words\" \"$(touch /tmp/no)\"").unwrap();
        assert_eq!(options.env["WINEDLLOVERRIDES"], "winhttp=n,b;version=n,b");
        assert_eq!(options.args, ["--name", "two words", "$(touch /tmp/no)"]);
        assert_eq!(parse(&describe(&options)).unwrap().args, options.args);
        assert!(parse("--name \"unclosed").is_err());
        let equals = parse("%command% foo=bar \"C:\\\\mods\\\\file\"").unwrap();
        let roundtrip = parse(&describe(&equals)).unwrap();
        assert!(roundtrip.env.is_empty());
        assert_eq!(roundtrip.args, equals.args);
        assert_eq!(parse("-a\n-b").unwrap().args, ["-a", "-b"]);
        assert!(parse(&"x".repeat(4097)).is_err());
    }
}

#[cfg(test)]
mod vulkan_tests {
    use super::*;

    #[test]
    fn installed_dlssnr_keeps_the_configured_afmf_and_monitoring_chain() {
        let mut command = Command::new("fixture-game");
        command.arg("original").env("AFMF_ENABLE", "1")
            .env("MANGOHUD_CONFIGFILE", "/fixture/MangoHUD.conf")
            .env("MANGOHUD_CONFIG", "read_cfg,fps_limit=144,no_display=1");
        command.env("VK_INSTANCE_LAYERS","VK_LAYER_VALVE_steam_overlay_64:VK_LAYER_PELIGAMES_overlay:VK_LAYER_AFMF:VK_LAYER_MANGOHUD_overlay_x86_64")
            .env("VK_ADD_LAYER_PATH","/fixture/mango:/fixture/afmf").env("AFMF_ASYNC","1").env("DISABLE_MANGOHUD","1")
            .env("MANGOHUD_CONFIG","read_cfg,fps_limit=144,no_display=1,vsync=-1");
        let options = r#"VK_ADD_LAYER_PATH="/fixture/game with spaces/int4/layer:/fixture/control/layer" VK_INSTANCE_LAYERS=VK_LAYER_DLSSNR_int4:VK_LAYER_DLSSNR_control WINEDLLOVERRIDES="dxgi=n,b" %command% -dx12"#;
        apply_custom(&mut command, options).unwrap();
        let environment: BTreeMap<_, _> = command.get_envs()
            .map(|(key,value)| (key.to_string_lossy().into_owned(), value.map(|v|v.to_string_lossy().into_owned()))).collect();
        assert_eq!(environment["VK_INSTANCE_LAYERS"].as_deref(), Some("VK_LAYER_DLSSNR_int4:VK_LAYER_DLSSNR_control:VK_LAYER_VALVE_steam_overlay_64:VK_LAYER_PELIGAMES_overlay:VK_LAYER_AFMF:VK_LAYER_MANGOHUD_overlay_x86_64"));
        assert_eq!(environment["VK_ADD_LAYER_PATH"].as_deref(), Some("/fixture/game with spaces/int4/layer:/fixture/control/layer:/fixture/mango:/fixture/afmf"));
        assert_eq!(environment["MANGOHUD_CONFIG"].as_deref(), Some("read_cfg,fps_limit=144,no_display=1,vsync=-1"));
        assert_eq!(environment["AFMF_ASYNC"].as_deref(), Some("1"));
        assert_eq!(environment["WINEDLLOVERRIDES"].as_deref(), Some("dxgi=n,b"));
        assert_eq!(command.get_args().collect::<Vec<_>>(), ["original", "-dx12"]);
    }
}
