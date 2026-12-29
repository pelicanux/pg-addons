//! OAuth account, NXM downloads & watcher, launch options, logs, folder opener, reports & backups.
use super::{super::mod_backup::Report as BackupReport, AccountState};
use crate::{
    account_oauth, oauth,
    tauri::{self, Emitter, Manager},
};
use std::path::{Path, PathBuf};

async fn account_state_from(result: Result<Option<crate::account_oauth::NexusAccount>, String>) -> Result<AccountState, String> {
    let (account, keyring_error) = match result {
        Ok(acc) => (acc, None),
        Err(err) => (None, Some(err)),
    };
    let pending = oauth::nexus_oauth_status().await.pending;
    let temporary = account_oauth::is_temporary().unwrap_or(false);
    let in_use = account_oauth::storage_in_use().unwrap_or(false);
    Ok(AccountState {
        account,
        pending,
        temporary,
        in_use,
        keyring_error,
    })
}

pub async fn account_state() -> Result<AccountState, String> {
    account_state_from(account_oauth::load_nexus_account().await).await
}

pub async fn refresh_account_state() -> Result<AccountState, String> {
    account_state_from(account_oauth::refresh_nexus_account().await).await
}

pub async fn start_oauth(language: &str) -> Result<String, String> {
    let (tx, rx) = tokio::sync::oneshot::channel::<Result<String, String>>();
    let tx = std::sync::Arc::new(std::sync::Mutex::new(Some(tx)));
    let tx_open = tx.clone();
    let browser: crate::oauth::Browser = std::sync::Arc::new(move |url: String| {
        if let Ok(mut guard) = tx_open.lock() {
            if let Some(sender) = guard.take() {
                let _ = sender.send(Ok(url));
            }
        }
        Ok(())
    });
    let lang = Some(language.to_string());
    let tx_err = tx.clone();
    tokio::spawn(async move {
        if let Err(err) = oauth::connect_nexus_oauth(browser, lang).await {
            let sent = tx_err
                .lock()
                .ok()
                .and_then(|mut g| g.take())
                .is_some_and(|sender| sender.send(Err(err.clone())).is_ok());
            if !sent && err != "Login Nexus cancelado." {
                let _ = tauri::app_handle().emit("nexus-error", err);
            }
        }
    });
    tokio::time::timeout(std::time::Duration::from_secs(5), rx)
        .await
        .map_err(|_| "Tempo esgotado ao iniciar autorização Nexus.".to_string())?
        .map_err(|_| "Falha ao obter endereço de autorização Nexus.".to_string())?
}

pub async fn cancel_oauth() {
    oauth::cancel_nexus_oauth().await;
}

pub async fn disconnect_oauth() -> Result<(), String> {
    account_oauth::disconnect_nexus_account().await
}

pub fn set_temporary_storage(temporary: bool) -> Result<(), String> {
    account_oauth::set_temporary(temporary)
}

pub use super::super::nexus_downloads::DownloadHistoryEntry;

pub fn receive_nxm(url: &str) -> Result<(), String> {
    super::super::nexus_downloads::receive(&tauri::app_handle(), url)
}

pub fn list_downloads() -> Result<Vec<super::super::nexus_downloads::Download>, String> {
    let handle = tauri::app_handle();
    let state = handle.state::<super::super::nexus_downloads::Downloads>();
    super::super::nexus_downloads::list_nexus_downloads(state)
}

pub fn claim_waiting_downloads(game_id: &str, domain: &str) {
    super::super::nexus_downloads::restore_stopped(&tauri::app_handle(), game_id);
    super::super::nexus_downloads::claim_waiting_for_game(&tauri::app_handle(), game_id, domain);
}

pub fn download_history(game_id: &str) -> Vec<DownloadHistoryEntry> {
    super::super::nexus_downloads::list_history(game_id)
}

pub fn remove_download_history(game_id: &str, id: &str) -> Result<(), String> {
    super::super::nexus_downloads::remove_history_entry(game_id, id)
}

pub fn clear_download_history(game_id: &str) -> Result<(), String> {
    super::super::nexus_downloads::clear_history(game_id)
}

pub fn start_download(id: &str, game_id: &str) -> Result<(), String> {
    super::super::nexus_downloads::start_nexus_download(
        tauri::app_handle(),
        id.to_string(),
        game_id.to_string(),
    )
}

pub async fn retry_download(id: &str) -> Result<(), String> {
    super::super::nexus_downloads::retry_nexus_download(tauri::app_handle(), id.to_string()).await
}

pub fn cancel_download(id: &str) -> Result<(), String> {
    let handle = tauri::app_handle();
    let state = handle.state::<super::super::nexus_downloads::Downloads>();
    super::super::nexus_downloads::cancel_nexus_download(handle.clone(), state, id.to_string())
}

pub fn watch_enabled() -> bool {
    super::super::nexus_download_watch::enabled()
}

pub fn set_watch_enabled(enabled: bool) {
    super::super::nexus_download_watch::set_enabled(&tauri::app_handle(), enabled);
}

pub fn is_watch_running() -> bool {
    super::super::nexus_download_watch::is_running()
}

pub async fn import_download_file(id: &str, path: &Path) -> Result<(), String> {
    super::super::nexus_downloads::import_browser_download(&tauri::app_handle(), id, path).await
}

pub async fn register_nxm_handler() -> Result<(), String> {
    super::super::nexus_downloads::register_nexus_handler().await
}

pub fn nxm_desktop_matches_binary(desktop_content: &str, binary: &Path) -> bool {
    let Ok(arg) = crate::core::pelinstall::exec_arg(&binary.to_string_lossy()) else {
        return false;
    };
    let expected = format!("Exec=/usr/bin/env {arg} --nxm %u");
    desktop_content.lines().any(|line| line.trim() == expected)
}

pub fn nxm_handler_registered() -> bool {
    let Some(path) = dirs::data_dir().map(|d| d.join("applications/peligames-nxm.desktop")) else {
        return false;
    };
    let Ok(content) = std::fs::read_to_string(path) else {
        return false;
    };
    use crate::core::pelinstall::{launcher_binary, link_command, link_launcher};
    if let Some(launcher) = link_launcher() {
        return link_command(Some(&launcher))
            .is_ok_and(|command| content.lines().any(|line| line.trim() == format!("Exec={command}")));
    }
    launcher_binary().is_ok_and(|binary| nxm_desktop_matches_binary(&content, &binary))
}

pub async fn launch_game(game_id: &str) -> Result<(), String> {
    super::super::nexus_local::launch_nexus_game(game_id.to_string()).await?;
    Ok(())
}

pub async fn stop_game(game_id: &str) -> Result<(), String> {
    super::super::nexus_local::stop_nexus_game(game_id.to_string()).await?;
    Ok(())
}

pub async fn get_launch_options(game_id: &str) -> Result<serde_json::Value, String> {
    let opts =
        super::super::nexus_launch_options::get_nexus_launch_options(game_id.to_string()).await?;
    serde_json::to_value(opts).map_err(|e| e.to_string())
}

pub async fn save_launch_options(game_id: &str, opts: Option<String>) -> Result<(), String> {
    let id = game_id.to_string();
    if let Some(ref v) = opts {
        super::super::nexus_launch_options::validate_custom(v)?;
    }
    tokio::task::spawn_blocking(move || super::super::nexus_local::save_launch_options(&id, opts))
        .await
        .map_err(|e| e.to_string())??;
    Ok(())
}

pub async fn read_game_logs(game_id: &str, previous: bool) -> Result<String, String> {
    super::super::nexus_local::read_nexus_logs(game_id.to_string(), previous).await
}

pub async fn read_loader_logs(game_id: &str) -> Result<String, String> {
    super::super::nexus_local::read_nexus_mod_logs(game_id.to_string()).await
}

pub async fn logs_folder(game_id: &str) -> Result<PathBuf, String> {
    let id = game_id.to_string();
    tokio::task::spawn_blocking(move || {
        let g = super::super::nexus_local::diagnostic_game(&id)?;
        let dir = super::super::nexus_profile::directory(&g)?.join("logs");
        let _ = std::fs::create_dir_all(&dir);
        Ok(dir)
    })
    .await
    .map_err(|e| e.to_string())?
}

pub async fn clear_game_logs(game_id: &str) -> Result<(), String> {
    let id = game_id.to_string();
    tokio::task::spawn_blocking(move || {
        let g = super::super::nexus_local::diagnostic_game(&id)?;
        let dir = super::super::nexus_profile::directory(&g)?.join("logs");
        for name in ["current.log", "previous.log"] {
            let p = dir.join(name);
            if p.is_file() {
                let _ = std::fs::remove_file(p);
            }
        }
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
}

pub fn open_folder(path: &Path) -> Result<(), String> {
    let target = if path.is_file() {
        path.parent().unwrap_or(path)
    } else {
        path
    };
    open_local_path(target)
}

pub fn open_file(path: &Path) -> Result<(), String> {
    if !path.is_file() {
        return Err("Arquivo indisponível.".into());
    }
    open_local_path(path)
}

fn open_local_path(path: &Path) -> Result<(), String> {
    if !path.is_absolute() || path.to_string_lossy().contains('\0') {
        return Err("Caminho inválido.".into());
    }
    std::process::Command::new("xdg-open")
        .arg(path)
        .env_remove("LD_LIBRARY_PATH")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|e| format!("Falha ao abrir o caminho: {e}"))?;
    Ok(())
}

pub async fn export_report(game_id: &str, description: &str) -> Result<PathBuf, String> {
    let id = game_id.to_string();
    let desc = description.to_string();
    let report = tokio::task::spawn_blocking(move || {
        super::super::nexus_reports::export_nexus_report(id, "PeliGames Native".into(), desc)
    })
    .await
    .map_err(|e| e.to_string())??;
    let v = serde_json::to_value(report).map_err(|e| e.to_string())?;
    Ok(PathBuf::from(v["path"].as_str().unwrap_or_default()))
}

pub async fn backup_settings() -> Result<serde_json::Value, String> {
    let s = super::super::mod_backup::load_mod_backup_settings().await?;
    serde_json::to_value(s).map_err(|e| e.to_string())
}

pub async fn set_backup_settings(per_game: bool) -> Result<(), String> {
    super::super::mod_backup::set_mod_backup_settings(per_game).await?;
    Ok(())
}

pub async fn backup_status(game_id: Option<&str>) -> Result<serde_json::Value, String> {
    let list = super::super::mod_backup::nexus_backup_status(game_id.map(str::to_string)).await?;
    serde_json::to_value(list).map_err(|e| e.to_string())
}

pub async fn set_game_backup(game_id: &str, enabled: bool) -> Result<(), String> {
    super::super::mod_backup::set_nexus_game_backup(game_id.to_string(), enabled).await?;
    Ok(())
}

pub async fn delete_game_backup(game_id: &str) -> Result<(), String> {
    super::super::mod_backup::delete_nexus_game_backup(game_id.to_string()).await?;
    Ok(())
}

pub async fn delete_all_backups() -> Result<(), String> {
    super::super::mod_backup::delete_all_mod_backups().await?;
    Ok(())
}

pub async fn create_backup_zip(destination_dir: &str) -> Result<BackupReport, String> {
    super::super::mod_backup::create_mod_backup(destination_dir.to_string()).await
}

pub async fn restore_backup_zip(source_zip: &str) -> Result<BackupReport, String> {
    super::super::mod_backup::restore_mod_backup(source_zip.to_string()).await
}

pub async fn recover_from_disk(directory: &str) -> Result<BackupReport, String> {
    super::super::mod_backup::recover_mods_from_disk(directory.to_string()).await
}
