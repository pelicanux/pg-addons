//! Receive `nxm://` links invoked via desktop MIME association and forward them safely to the running service daemon (or durable pending queue), plus notify the GPUI host window to focus the owning game tab.
use crate::{commands::{nexus_collections, nexus_discovery, nexus_downloads, nexus_local, scanner}, compat::installed_library, core::paths, nxm, tauri};
use std::{
    collections::BTreeMap,
    fs,
    io::{Read, Write},
    os::unix::net::{UnixListener, UnixStream},
    path::{Path, PathBuf},
    sync::OnceLock,
    time::Duration,
};

static SERVER_STARTED: OnceLock<()> = OnceLock::new();

fn runtime_socket_dir() -> PathBuf {
    std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(std::env::temp_dir)
}

fn socket_path() -> PathBuf {
    runtime_socket_dir().join("peligames-nexus.sock")
}

pub fn host_nav_socket_path() -> PathBuf {
    runtime_socket_dir().join("peligames-native-nav.sock")
}

fn pending_dir() -> Result<PathBuf, String> {
    Ok(paths::addon_path("pending-nxm")?)
}

pub fn notify_host_navigation(
    addon_id: &str,
    game_directory: Option<&str>,
    game_id: Option<&str>,
    category: &str,
) {
    let _ = send_host_message(serde_json::json!({
        "addon_id": addon_id,
        "game_directory": game_directory,
        "game_id": game_id,
        "category": category,
    }));
}

pub fn open_external_url(url: &str) -> Result<(), String> {
    send_host_message(serde_json::json!({ "external_url": url }))
}

fn send_host_message(payload: serde_json::Value) -> Result<(), String> {
    let mut stream = UnixStream::connect(host_nav_socket_path())
        .map_err(|e| format!("Não foi possível conectar ao PeliGames: {e}"))?;
    stream.set_write_timeout(Some(Duration::from_millis(500))).map_err(|e| e.to_string())?;
    let bytes = serde_json::to_vec(&payload).map_err(|e| e.to_string())?;
    stream.write_all(&bytes).map_err(|e| e.to_string())
}

pub fn resolve_domain_target(domain: &str) -> Option<(String, Option<String>)> {
    if domain.trim().is_empty() {
        return None;
    }
    let ws_matches = nexus_local::domain_targets(domain);
    if ws_matches.len() == 1 {
        return ws_matches.into_iter().next();
    }
    if ws_matches.len() > 1 {
        return None;
    }

    let mut candidates: BTreeMap<PathBuf, (String, Option<String>)> = BTreeMap::new();
    let mut inspect_dir = |source: &Path, host_id: Option<String>| {
        let Some((root, dom)) = nexus_discovery::supported_domain(source) else {
            return;
        };
        if dom.eq_ignore_ascii_case(domain) {
            let canon = fs::canonicalize(&root).unwrap_or_else(|_| root.clone());
            candidates
                .entry(canon)
                .or_insert_with(|| (root.to_string_lossy().into_owned(), host_id));
        }
    };

    if let Ok(entries) = installed_library::list(false) {
        for entry in entries {
            let candidate = if !entry.directory.is_empty() {
                Path::new(&entry.directory)
            } else {
                Path::new(&entry.executable)
            };
            if !candidate.as_os_str().is_empty() {
                let host_id = (!entry.path.is_empty()).then_some(entry.path);
                inspect_dir(candidate, host_id);
            }
        }
    }

    if let Some(home) = dirs::home_dir() {
        for lib in scanner::steam_libraries(&home) {
            let steamapps = lib.join("steamapps");
            let Ok(entries) = fs::read_dir(&steamapps) else {
                continue;
            };
            for entry in entries.flatten().take(5000) {
                let path = entry.path();
                if path.extension().and_then(|e| e.to_str()) == Some("acf") {
                    if let Some((_, _, installdir)) = scanner::parse_acf_file(&path) {
                        inspect_dir(&steamapps.join("common").join(installdir), None);
                    }
                }
            }
        }
    }

    if candidates.len() == 1 {
        candidates.into_values().next()
    } else {
        None
    }
}

pub fn send_cli_nxm(raw_url: &str) -> Result<(), String> {
    let (domain, category) = if let Ok(req) = nxm::parse(raw_url) {
        (Some(req.domain), "downloads")
    } else if let Ok(col) = nexus_collections::parse_reference(raw_url) {
        (col.domain, "mods")
    } else {
        nxm::parse(raw_url)?;
        unreachable!()
    };

    let sock = socket_path();
    if let Ok(mut stream) = UnixStream::connect(&sock) {
        stream
            .write_all(raw_url.as_bytes())
            .and_then(|_| stream.flush())
            .map_err(|e| format!("Falha ao enviar link NXM: {e}"))?;
        return Ok(());
    }
    let dir = pending_dir()?;
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let name = format!("{}.nxm", uuid::Uuid::new_v4());
    fs::write(dir.join(name), raw_url.as_bytes()).map_err(|e| e.to_string())?;
    if let Some((game_dir, game_id)) = domain.and_then(|dom| resolve_domain_target(&dom)) {
        notify_host_navigation("nexus", Some(&game_dir), game_id.as_deref(), category);
    } else {
        notify_host_navigation("nexus", None, None, category);
    }
    Ok(())
}

pub fn ensure_listener() {
    SERVER_STARTED.get_or_init(|| {
        let sock = socket_path();
        let _ = fs::remove_file(&sock);
        if let Ok(listener) = UnixListener::bind(&sock) {
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = fs::set_permissions(&sock, fs::Permissions::from_mode(0o600));
            }
            std::thread::Builder::new()
                .name("nexus-nxm-ipc".into())
                .spawn(move || {
                    for stream in listener.incoming().flatten() {
                        let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
                        let mut reader = stream.take(4096);
                        let mut buf = String::new();
                        if reader.read_to_string(&mut buf).is_ok() {
                            let url = buf.trim();
                            if !url.is_empty() {
                                let _ = nexus_downloads::receive(&tauri::app_handle(), url);
                            }
                        }
                    }
                })
                .ok();
        }
        drain_pending();
    });
}

pub fn drain_pending() {
    let Ok(dir) = pending_dir() else {
        return;
    };
    let Ok(entries) = fs::read_dir(&dir) else {
        return;
    };
    for entry in entries.flatten().take(64) {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) == Some("nxm") {
            if let Ok(url) = fs::read_to_string(&path) {
                let _ = fs::remove_file(&path);
                let trimmed = url.trim();
                if !trimmed.is_empty() {
                    let _ = nexus_downloads::receive(&tauri::app_handle(), trimmed);
                }
            }
        }
    }
}
