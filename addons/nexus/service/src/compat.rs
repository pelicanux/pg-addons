//! Standalone add-on runtime compatibility adapters for PeliGames core paths, launch env,
//! bounded logs, privacy redaction, and library registry access.
pub use crate::nxm;

pub mod paths {
    pub use peligames_mod_config::{layout, names};
    use std::{
        fs,
        path::{Path, PathBuf},
        sync::RwLock,
    };

    pub const APP_IDENTIFIER: &str = "com.pelicano.peligames";
    static ROOT: RwLock<Option<PathBuf>> = RwLock::new(None);
    static ADDON_DIR: RwLock<Option<PathBuf>> = RwLock::new(None);

    pub fn set_component_directory(component_directory: &Path) {
        // Expected layout: <root>/components/addons/nexus (or legacy <root>/components/Mods/Nexus)
        let root = if component_directory.ends_with("components/addons/nexus")
            || component_directory.ends_with("components/Mods/Nexus")
        {
            component_directory
                .parent()
                .and_then(Path::parent)
                .and_then(Path::parent)
                .map(Path::to_path_buf)
        } else {
            None
        };
        if let Ok(mut guard) = ADDON_DIR.write() {
            *guard = Some(component_directory.to_path_buf());
        }
        if let Some(root) = root {
            if let Ok(mut guard) = ROOT.write() {
                *guard = Some(root);
            }
        }
    }

    pub fn set_root(root: PathBuf) {
        if let Ok(mut guard) = ROOT.write() {
            *guard = Some(root);
        }
    }

    pub fn app_root() -> Result<PathBuf, String> {
        if let Ok(guard) = ROOT.read() {
            if let Some(root) = &*guard {
                return Ok(root.clone());
            }
        }
        if let Ok(dir) = std::env::var("PELIGAMES_ROOT") {
            if !dir.is_empty() {
                return Ok(PathBuf::from(dir));
            }
        }
        Ok(dirs::config_dir()
            .ok_or("Config directory unavailable")?
            .join("PeliGames"))
    }

    pub fn app_path(key: impl AsRef<Path>) -> Result<PathBuf, String> {
        Ok(layout::join(&app_root()?, key))
    }

    pub fn addon_root() -> Result<PathBuf, String> {
        if let Ok(guard) = ADDON_DIR.read() {
            if let Some(dir) = &*guard {
                return Ok(dir.clone());
            }
        }
        app_path(format!("{}/nexus", layout::ADDON_COMPONENTS))
    }

    pub fn addon_path(key: impl AsRef<Path>) -> Result<PathBuf, String> {
        Ok(addon_root()?.join(key))
    }

    #[cfg(test)]
    pub fn reset_for_test() {
        if let Ok(mut guard) = ADDON_DIR.write() {
            *guard = None;
        }
        if let Ok(mut guard) = ROOT.write() {
            *guard = None;
        }
    }

    pub fn replace_symlink(link: &Path, target: &Path) -> Result<(), String> {
        #[cfg(unix)]
        {
            if let Some(parent) = link.parent() {
                fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                let temp = parent.join(format!(".link-{}.tmp", uuid::Uuid::new_v4()));
                std::os::unix::fs::symlink(target, &temp).map_err(|e| e.to_string())?;
                if let Err(e) = fs::rename(&temp, link) {
                    let _ = fs::remove_file(&temp);
                    return Err(e.to_string());
                }
                return Ok(());
            }
        }
        let _ = (link, target);
        Err("Symlink unsupported".into())
    }
}

pub mod env_utils {
    pub use peligames_mod_config::process::{bundle_dir, host_environment};
}

pub mod bounded_logs {
    use std::{
        fs,
        io::{Read, Seek, SeekFrom, Write},
        path::Path,
        time::{Duration, SystemTime},
    };

    pub const MAX_BYTES: usize = 1024 * 1024;
    const RETENTION: Duration = Duration::from_secs(7 * 24 * 3600);

    pub fn read(path: &Path) -> Result<String, String> {
        let meta = fs::symlink_metadata(path).map_err(|e| e.to_string())?;
        if meta.file_type().is_symlink() || !meta.is_file() {
            return Err("Invalid log file".into());
        }
        let mut file = fs::File::open(path).map_err(|e| e.to_string())?;
        let start = meta.len().saturating_sub(MAX_BYTES as u64);
        file.seek(SeekFrom::Start(start)).map_err(|e| e.to_string())?;
        let mut buf = Vec::new();
        file.take(MAX_BYTES as u64)
            .read_to_end(&mut buf)
            .map_err(|e| e.to_string())?;
        Ok(String::from_utf8_lossy(&buf).into_owned())
    }

    pub fn append(path: &Path, data: &[u8]) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        if fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink()) {
            return Err("Cannot write to log symlink".into());
        }
        let mut file = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .map_err(|e| e.to_string())?;
        file.write_all(data).map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn capture(command: &mut std::process::Command, log_path: &Path) -> Result<(), String> {
        if let Some(parent) = log_path.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let file = fs::File::create(log_path).map_err(|e| e.to_string())?;
        let err = file.try_clone().map_err(|e| e.to_string())?;
        command
            .stdout(std::process::Stdio::from(file))
            .stderr(std::process::Stdio::from(err));
        Ok(())
    }

    pub fn remove_directory(path: &Path) -> Result<(), String> {
        if fs::symlink_metadata(path).is_ok_and(|m| !m.file_type().is_symlink()) {
            fs::remove_dir_all(path).map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    pub fn sweep(dir: &Path) {
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        let now = SystemTime::now();
        for entry in entries.flatten().take(512) {
            let path = entry.path();
            if let Ok(meta) = fs::symlink_metadata(&path) {
                if meta.is_file()
                    && !meta.file_type().is_symlink()
                    && meta
                        .modified()
                        .ok()
                        .and_then(|m| now.duration_since(m).ok())
                        .is_some_and(|age| age > RETENTION)
                {
                    let _ = fs::remove_file(path);
                }
            }
        }
    }
}

pub mod logger {
    pub fn event(level: &str, message: &str) {
        if let Ok(path) = super::paths::app_path("launcher.log") {
            let line = format!("[nexus/{level}] {message}\n");
            let _ = super::bounded_logs::append(&path, line.as_bytes());
        }
        eprintln!("[nexus/{level}] {message}");
    }
}

pub mod report_privacy {
    use serde_json::{Map, Value};

    pub fn sanitize(text: &str) -> String {
        let mut private_block = false;
        text.lines()
            .map(|line| {
                let clean: String = line
                    .chars()
                    .filter(|c| !c.is_control() || *c == '\t')
                    .collect();
                let lower = clean.to_ascii_lowercase();
                if lower.contains("-----begin") && lower.contains("private key") {
                    private_block = true;
                }
                if private_block {
                    if lower.contains("-----end") {
                        private_block = false;
                    }
                    return "[bloco privado removido]".to_string();
                }
                if [
                    "password",
                    "passwd",
                    "senha",
                    "secret",
                    "token",
                    "authorization",
                    "api_key",
                    "apikey",
                    "api-key",
                    "cookie",
                    "bearer ",
                    "nxm://",
                    "signature=",
                    "key=",
                    "private key",
                    "launchoptions",
                    "launch_options",
                    "username",
                    "user_name",
                    "hostname",
                    "cmd\t",
                    "command:",
                    "arguments:",
                    "argv=",
                    "authcode",
                    "auth_code",
                ]
                .iter()
                .any(|key| lower.contains(key))
                {
                    return "[linha com dados privados removida]".to_string();
                }
                let mut result = String::new();
                let mut chars = clean.char_indices().peekable();
                while let Some((i, c)) = chars.next() {
                    let rest = &clean[i..];
                    let path = (c == '/'
                        && (i == 0
                            || !clean[..i]
                                .chars()
                                .next_back()
                                .is_some_and(|p| p.is_alphanumeric())))
                        || (c.is_ascii_alphabetic()
                            && (rest.as_bytes().get(1..3) == Some(b":\\")
                                || rest.as_bytes().get(1..3) == Some(b":/")))
                        || rest.starts_with("\\\\")
                        || rest
                            .get(..14)
                            .is_some_and(|s| s.eq_ignore_ascii_case("drive_c/users/"));
                    let url = rest.starts_with("https://") || rest.starts_with("http://");
                    if path || url {
                        result.push_str(if url {
                            "[endereço removido]"
                        } else {
                            "[caminho removido]"
                        });
                        while chars
                            .peek()
                            .is_some_and(|(_, ch)| !matches!(ch, '\'' | '"' | ';' | '>' | '<'))
                        {
                            chars.next();
                        }
                    } else {
                        result.push(c);
                    }
                }
                result
                    .split_whitespace()
                    .map(|word| {
                        let network = word
                            .split(|c: char| {
                                !(c.is_ascii_hexdigit() || matches!(c, ':' | '.' | '[' | ']'))
                            })
                            .any(|part| {
                                part.parse::<std::net::IpAddr>().is_ok()
                                    || part.parse::<std::net::SocketAddr>().is_ok()
                                    || (part.len() == 17 && part.split(':').count() == 6)
                            });
                        let id = word.chars().filter(|c| c.is_ascii_digit()).count() >= 17;
                        let opaque = word
                            .split(|c: char| !(c.is_ascii_alphanumeric() || c == '-'))
                            .any(|part| {
                                uuid::Uuid::parse_str(part).is_ok()
                                    || (part.len() >= 32
                                        && part.chars().all(|c| c.is_ascii_hexdigit()))
                            });
                        if word.contains('@') || network || id || opaque {
                            "[identificador removido]".to_string()
                        } else {
                            word.to_string()
                        }
                    })
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    pub fn select(value: &Value, fields: &[&str]) -> Value {
        let mut out = Map::new();
        for key in fields {
            if let Some(value) = value.get(*key) {
                if value.is_boolean() || value.is_number() || value.is_null() {
                    out.insert((*key).into(), value.clone());
                } else if let Some(text) = value.as_str() {
                    out.insert(
                        (*key).into(),
                        Value::String(sanitize(&text.chars().take(160).collect::<String>())),
                    );
                }
            }
        }
        Value::Object(out)
    }
}

pub mod launch_environment {
    use std::{
        ffi::{OsStr, OsString},
        os::unix::ffi::{OsStrExt, OsStringExt},
        process::Command,
    };

    pub fn is_vulkan_list(key: &OsStr) -> bool {
        matches!(
            key.to_str(),
            Some("VK_INSTANCE_LAYERS" | "VK_ADD_LAYER_PATH" | "VK_LAYER_PATH")
        )
    }

    fn value(command: &Command, key: &str) -> Option<OsString> {
        command
            .get_envs()
            .find(|(name, _)| *name == key)
            .and_then(|(_, value)| value.map(OsString::from))
    }

    fn combined(base: &OsStr, additions: &OsStr) -> OsString {
        let mut existing: Vec<&[u8]> = Vec::new();
        for item in base
            .as_bytes()
            .split(|b| *b == b':')
            .filter(|item| !item.is_empty())
        {
            if !existing.contains(&item) {
                existing.push(item);
            }
        }
        let mut items: Vec<&[u8]> = Vec::new();
        for item in additions
            .as_bytes()
            .split(|b| *b == b':')
            .filter(|item| !item.is_empty())
        {
            if !existing.contains(&item) && !items.contains(&item) {
                items.push(item);
            }
        }
        items.extend(existing);
        OsString::from_vec(items.join(&b':'))
    }

    pub fn apply(command: &mut Command, overrides: &Command) {
        for (key, next) in overrides.get_envs() {
            match next {
                Some(next) if is_vulkan_list(key) => {
                    let previous = command
                        .get_envs()
                        .find(|(name, _)| *name == key)
                        .and_then(|(_, value)| value);
                    let merged = match previous {
                        Some(base) => combined(base, next),
                        None => next.to_os_string(),
                    };
                    if !merged.is_empty() {
                        command.env(key, merged);
                    }
                }
                Some(next) => {
                    command.env(key, next);
                }
                None => {
                    command.env_remove(key);
                }
            }
        }
        let _ = value(command, "");
    }
}

pub mod game_installation {
    #[cfg(unix)]
    use std::os::unix::fs::PermissionsExt;
    use std::{
        fs,
        path::{Path, PathBuf},
        process::Command,
    };

    pub fn executable_file(path: &Path) -> bool {
        #[cfg(unix)]
        {
            path.is_file()
                && fs::metadata(path)
                    .map(|m| m.permissions().mode() & 0o111 != 0)
                    .unwrap_or(false)
        }
        #[cfg(not(unix))]
        {
            path.is_file()
        }
    }

    pub fn wine_server(runner: &Path) -> Option<PathBuf> {
        let bin = if runner.is_file() {
            runner.parent()?.to_path_buf()
        } else {
            runner.join("bin")
        };
        ["wineserver", "wineserver64"]
            .into_iter()
            .map(|name| bin.join(name))
            .find(|path| executable_file(path))
    }

    pub fn native_wine(runner: &Path) -> Option<PathBuf> {
        if runner.is_file() {
            let name = runner.file_name()?.to_str()?;
            return (["wine", "wine64", "wine-stable", "wine-staging"].contains(&name)
                && executable_file(runner)
                && wine_server(runner).is_some())
            .then(|| runner.to_path_buf());
        }
        let wine = runner.join("bin/wine");
        (!runner.join("proton").is_file() && executable_file(&wine) && wine_server(runner).is_some())
            .then_some(wine)
    }

    pub fn validate_proton(value: &str) -> Result<PathBuf, String> {
        let value = value.trim();
        let path = if let Some(rest) = value.strip_prefix("~/") {
            dirs::home_dir()
                .ok_or("Pasta pessoal indisponível.")?
                .join(rest)
        } else {
            PathBuf::from(value)
        };
        if !path.is_absolute() {
            return Err("Use caminho absoluto para Proton/Wine.".into());
        }
        if path.is_file() && native_wine(&path).is_some() {
            return Ok(path);
        }
        let proton = path
            .canonicalize()
            .map_err(|e| format!("Proton não encontrado: {e}"))?;
        if !executable_file(&proton.join("proton")) && native_wine(&proton).is_none() {
            return Err("A versão selecionada não contém um executável Proton ou Wine.".into());
        }
        Ok(proton)
    }

    pub fn wine_environment(command: &mut Command, runner: &Path, prefix: &Path) {
        command.env("WINEPREFIX", prefix);
        if let Some(server) = wine_server(runner) {
            command.env("WINESERVER", server);
        }
    }

    pub fn find_umu() -> Result<PathBuf, String> {
        if let Some(paths) = std::env::var_os("PATH") {
            for directory in std::env::split_paths(&paths) {
                let candidate = directory.join("umu-run");
                if executable_file(&candidate) {
                    return candidate.canonicalize().map_err(|e| e.to_string());
                }
            }
        }
        if let Some(home) = dirs::home_dir() {
            let candidate = home.join(".local/bin/umu-run");
            if executable_file(&candidate) {
                return Ok(candidate);
            }
        }
        let managed = super::paths::app_path("runners/umu/umu-run")?;
        if executable_file(&managed) {
            return Ok(managed);
        }
        Err("umu-run não encontrado no sistema.".into())
    }
}

pub mod installed_library {
    use serde::{Deserialize, Serialize};
    use std::{
        fs,
        path::{Path, PathBuf},
    };

    #[derive(Clone, Debug, Serialize, Deserialize)]
    pub struct InstalledEntry {
        pub name: String,
        pub path: String,
        pub directory: String,
        pub executable: String,
        pub prefix: String,
        pub proton: String,
        #[serde(default)]
        pub cover_url: Option<String>,
        #[serde(default)]
        pub launcher: String,
    }

    pub fn list(_include_external: bool) -> Result<Vec<InstalledEntry>, String> {
        let native_index = super::paths::app_path("library/native-library.json")?;
        let mut out = Vec::new();
        if let Ok(bytes) = fs::read(&native_index) {
            if let Ok(values) = serde_json::from_slice::<Vec<serde_json::Value>>(&bytes) {
                for v in values {
                    let info = v.get("info");
                    let Some(name) = v
                        .get("name")
                        .and_then(|s| s.as_str())
                        .or_else(|| info.and_then(|i| i.get("name")).and_then(|s| s.as_str()))
                    else {
                        continue;
                    };
                    let executable = v
                        .get("executable")
                        .and_then(|s| s.as_str())
                        .unwrap_or_default();
                    let directory = v
                        .get("directory")
                        .and_then(|s| s.as_str())
                        .filter(|s| !s.is_empty())
                        .map(str::to_string)
                        .unwrap_or_else(|| {
                            Path::new(executable)
                                .parent()
                                .map(|p| p.to_string_lossy().into_owned())
                                .unwrap_or_default()
                        });
                    if directory.is_empty() && executable.is_empty() {
                        continue;
                    }
                    let path = v
                        .get("id")
                        .or_else(|| v.get("path"))
                        .and_then(|s| s.as_str())
                        .or_else(|| info.and_then(|i| i.get("path")).and_then(|s| s.as_str()))
                        .unwrap_or(executable)
                        .to_string();
                    let cover_url = v
                        .get("cover_url")
                        .and_then(|s| s.as_str())
                        .or_else(|| {
                            info.and_then(|i| i.get("cover_url"))
                                .and_then(|s| s.as_str())
                        })
                        .map(str::to_string);
                    let launcher = v
                        .get("launcher")
                        .and_then(|s| s.as_str())
                        .or_else(|| info.and_then(|i| i.get("launcher")).and_then(|s| s.as_str()))
                        .unwrap_or("PeliGames")
                        .to_string();
                    out.push(InstalledEntry {
                        name: name.to_string(),
                        path,
                        directory,
                        executable: executable.to_string(),
                        prefix: v
                            .get("prefix")
                            .and_then(|s| s.as_str())
                            .unwrap_or_default()
                            .to_string(),
                        proton: v
                            .get("proton")
                            .and_then(|s| s.as_str())
                            .unwrap_or_default()
                            .to_string(),
                        cover_url,
                        launcher,
                    });
                }
            }
        }
        Ok(out)
    }

    pub fn validate_replacement_prefix(value: &str) -> Result<PathBuf, String> {
        let path = PathBuf::from(value.trim());
        if !path.is_absolute() {
            return Err("Use caminho absoluto para o prefixo.".into());
        }
        if fs::symlink_metadata(&path).is_ok() {
            let meta = fs::symlink_metadata(&path).map_err(|e| e.to_string())?;
            if meta.file_type().is_symlink() || !meta.is_dir() {
                return Err("Prefixo inválido.".into());
            }
            if fs::read_dir(&path)
                .map(|mut d| d.next().is_some())
                .unwrap_or(true)
            {
                return Err("O novo prefixo deve estar vazio.".into());
            }
        }
        Ok(path)
    }

    pub fn ensure_prefix_writable(prefix: &Path) -> Result<(), String> {
        if let Some(parent) = prefix.parent() {
            if parent.exists() && fs::symlink_metadata(prefix).is_ok_and(|m| m.file_type().is_symlink())
            {
                return Err("Prefixo inválido.".into());
            }
        }
        Ok(())
    }
}

pub mod pelinstall {
    use std::path::{Path, PathBuf};

    #[derive(Clone, Copy, Default)]
    pub struct AppImageStatus {
        pub appimage: bool,
    }

    /// Whether the launcher runs from a downloaded AppImage instead of its installed copy.
    pub fn appimage_status() -> Result<AppImageStatus, String> {
        let appimage = launcher().is_some_and(|path| is_appimage(&path));
        Ok(AppImageStatus { appimage })
    }

    /// Type 1 and 2 AppImages carry this mark in the ELF header padding.
    pub(crate) fn is_appimage(path: &Path) -> bool {
        use std::io::Read;
        let mut header = [0; 11];
        std::fs::File::open(path).is_ok_and(|mut file| file.read_exact(&mut header).is_ok())
            && header.starts_with(b"\x7fELF")
            && matches!(&header[8..], b"AI\x01" | b"AI\x02")
    }

    /// Launcher that started this service, when it supports opening itself for links.
    fn launcher() -> Option<PathBuf> {
        std::env::var_os(peligames_addon_kit::protocol::LAUNCHER_ENV)
            .map(PathBuf::from)
            .filter(|path| path.is_absolute() && path.is_file())
    }

    pub fn launcher_binary() -> Result<PathBuf, String> {
        std::env::current_exe().map_err(|e| e.to_string())
    }

    /// Launcher that links can name. A downloaded AppImage may be moved or deleted at any time.
    pub fn link_launcher() -> Option<PathBuf> {
        launcher().filter(|path| !is_appimage(path))
    }

    /// Desktop command that receives a link: through the launcher, which opens if needed, or
    /// directly on this service when the launcher does not transport links.
    pub fn link_command(launcher: Option<&Path>) -> Result<String, String> {
        // xdg-utils 1.2.1 checks only the first word of Exec without unquoting it.
        // A fixed env executable keeps that check valid and preserves quoted paths.
        Ok(match launcher {
            Some(launcher) => format!(
                "/usr/bin/env {} --addon-link nexus %u",
                exec_arg(&launcher.to_string_lossy())?
            ),
            None => format!(
                "/usr/bin/env {} --nxm %u",
                exec_arg(&launcher_binary()?.to_string_lossy())?
            ),
        })
    }

    pub fn exec_arg(value: &str) -> Result<String, String> {
        if value.contains(['\0', '\n', '\r']) {
            return Err("Caminho inválido para o atalho.".into());
        }
        let mut quoted = String::from("\"");
        for ch in value.chars() {
            match ch {
                '\\' => quoted.push_str("\\\\\\\\"),
                '"' | '`' | '$' => {
                    quoted.push_str("\\\\");
                    quoted.push(ch);
                }
                '%' => quoted.push_str("%%"),
                _ => quoted.push(ch),
            }
        }
        quoted.push('"');
        Ok(quoted)
    }
}
