use crate::core::nxm;
use serde::{Deserialize, Serialize};
use std::{
    fs,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};
use super::{
    nexus_fetch::{fetch, Event, Failure, Source, WAITS},
    nexus_partial::{About, Partial},
};
use crate::tauri::{Emitter, Manager};
#[derive(Clone, Serialize)]
pub struct Download {
    pub id: String,
    pub domain: String,
    pub mod_id: u64,
    pub file_id: u64,
    pub game_id: Option<String>,
    pub name: String,
    pub status: String,
    pub received: u64,
    /// Bytes per second, once it is known.
    #[serde(skip)]
    pub speed: Option<u64>,
    pub total: Option<u64>,
    pub error: Option<String>,
    pub requirements: Option<super::nexus_catalog::Requirements>,
    pub auto_install: bool,
    pub mod_entry_id: Option<String>,
    /// Name of the collection this file belongs to, for the queue display.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub collection: Option<String>,
}
/// Curator data carried by a file queued from a Nexus Collection.
#[derive(Clone)]
pub(super) struct CollectionLink {
    pub curated: super::nexus_collections::Curated,
    /// `(mod_id, file_id)` in collection order, to keep the curator's priority.
    pub order: Arc<Vec<(u64, u64)>>,
}
struct Job {
    info: Download,
    request: Option<nxm::Request>,
    cancel: Arc<AtomicBool>,
    batch: Option<String>,
    collection: Option<CollectionLink>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DownloadHistoryEntry {
    pub id: String,
    pub domain: String,
    pub mod_id: u64,
    pub file_id: u64,
    pub name: String,
    pub status: String,
    pub bytes: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mod_entry_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub collection: Option<String>,
    pub finished_at: u64,
}

static HISTORY_LOCK: Mutex<()> = Mutex::new(());
const HISTORY_LIMIT: usize = 100;

fn history_file(game_id: &str) -> Result<std::path::PathBuf, String> {
    let game = super::nexus_local::diagnostic_game(game_id)?;
    Ok(super::nexus_profile::directory(&game)?.join("downloads-history.json"))
}

fn read_history_at(path: &std::path::Path) -> Vec<DownloadHistoryEntry> {
    let Ok(bytes) = fs::read(path) else {
        return Vec::new();
    };
    serde_json::from_slice(&bytes).unwrap_or_default()
}

fn write_history_at(path: &std::path::Path, entries: &[DownloadHistoryEntry]) -> Result<(), String> {
    let parent = path.parent().ok_or("Pasta de histórico inválida.")?;
    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    let temp = parent.join(format!(".downloads-history-{}.tmp", uuid::Uuid::new_v4()));
    let bytes = serde_json::to_vec_pretty(entries).map_err(|e| e.to_string())?;
    fs::write(&temp, bytes).map_err(|e| e.to_string())?;
    if let Err(err) = fs::rename(&temp, path) {
        let _ = fs::remove_file(&temp);
        return Err(err.to_string());
    }
    Ok(())
}

fn unix_now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn record_history(info: &Download) {
    if !matches!(
        info.status.as_str(),
        "installed" | "imported" | "cancelled" | "error"
    ) {
        return;
    }
    let Some(game_id) = info.game_id.as_deref() else {
        return;
    };
    let Ok(path) = history_file(game_id) else {
        return;
    };
    let entry = DownloadHistoryEntry {
        id: info.id.clone(),
        domain: info.domain.clone(),
        mod_id: info.mod_id,
        file_id: info.file_id,
        name: info.name.clone(),
        status: info.status.clone(),
        bytes: info.received,
        error: info.error.clone(),
        mod_entry_id: info.mod_entry_id.clone(),
        collection: info.collection.clone(),
        finished_at: unix_now_secs(),
    };
    let Ok(_guard) = HISTORY_LOCK.lock() else {
        return;
    };
    let mut entries = read_history_at(&path);
    entries.retain(|e| e.id != entry.id);
    entries.insert(0, entry);
    entries.truncate(HISTORY_LIMIT);
    let _ = write_history_at(&path, &entries);
}

pub(crate) fn list_history(game_id: &str) -> Vec<DownloadHistoryEntry> {
    let Ok(path) = history_file(game_id) else {
        return Vec::new();
    };
    let Ok(_guard) = HISTORY_LOCK.lock() else {
        return Vec::new();
    };
    read_history_at(&path)
}

pub(crate) fn remove_history_entry(game_id: &str, id: &str) -> Result<(), String> {
    let path = history_file(game_id)?;
    let _guard = HISTORY_LOCK.lock().map_err(|_| "Histórico indisponível.")?;
    let mut entries = read_history_at(&path);
    let before = entries.len();
    entries.retain(|e| e.id != id);
    if entries.len() != before {
        write_history_at(&path, &entries)?;
    }
    Ok(())
}

pub(crate) fn clear_history(game_id: &str) -> Result<(), String> {
    let path = history_file(game_id)?;
    let _guard = HISTORY_LOCK.lock().map_err(|_| "Histórico indisponível.")?;
    if path.is_file() {
        fs::remove_file(&path).map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn game_matches_domain(g: &super::nexus_local::NexusGame, domain: &str) -> bool {
    let eff = if !g.adapter.is_empty() {
        g.adapter.as_str()
    } else {
        g.nexus_domain.as_str()
    };
    eff.eq_ignore_ascii_case(domain)
}

fn game_host_target(g: &super::nexus_local::NexusGame) -> Option<(String, Option<String>)> {
    let dir = g.game["directory"].as_str().filter(|s| !s.is_empty())?;
    let host_id = g.game["id"].as_str().filter(|s| !s.is_empty()).map(str::to_string);
    Some((dir.to_string(), host_id))
}

/// Still on its way, as opposed to finished or stopped.
pub(crate) fn is_active(status: &str) -> bool {
    matches!(
        status,
        "preparing" | "queued" | "authorizing" | "verifying" | "waiting" | "downloading" | "pausing" | "importing" | "installing"
    )
}

/// Stopped before the end: it can go on, with what has arrived if there is something.
fn is_stopped(info: &Download) -> bool {
    matches!(info.status.as_str(), "paused" | "error") && info.file_id > 0 && info.mod_entry_id.is_none()
}

fn same_file(info: &Download, domain: &str, mod_id: u64, file_id: u64) -> bool {
    info.domain == domain && info.mod_id == mod_id && info.file_id == file_id
}

fn downloads_folder(game_id: &str) -> Result<std::path::PathBuf, String> {
    let game = super::nexus_local::diagnostic_game(game_id)?;
    Ok(super::nexus_profile::directory(&game)?.join("downloads"))
}

#[derive(Default)]
pub struct Downloads(Mutex<Vec<Job>>);
pub(super) fn cancelled(flag: &AtomicBool) -> Result<(), String> {
    if flag.load(Ordering::Relaxed) {
        Err("Download cancelado.".into())
    } else {
        Ok(())
    }
}
pub(super) async fn responsive<T>(
    future: impl std::future::Future<Output = Result<T, String>>,
    cancel: &AtomicBool,
) -> Result<T, String> {
    let mut future = Box::pin(future);
    loop {
        cancelled(cancel)?;
        if let Ok(result) = tokio::time::timeout(Duration::from_millis(100), &mut future).await {
            return result;
        }
    }
}
fn record_download(info: &Download) {
    if let Some(id)=&info.game_id {
        if let Ok(game)=super::nexus_local::diagnostic_game(id) {
            super::nexus_reports::event(&game,if info.status=="error" {"ERROR"} else {"INFO"},"download",&format!("{} | {}/mods/{} file={} | estado={} | bytes={} | {}",info.name,info.domain,info.mod_id,info.file_id,info.status,info.received,info.error.as_deref().unwrap_or("")));
        }
    }
}
fn update(app: &crate::tauri::AppHandle, id: &str, action: impl FnOnce(&mut Download)) {
    let changed = if let Ok(mut jobs) = app.state::<Downloads>().0.lock() {
        jobs.iter_mut().find(|j|j.info.id==id).and_then(|job| {
            let previous=(job.info.status.clone(),job.info.error.clone());action(&mut job.info);
            (previous != (job.info.status.clone(),job.info.error.clone())).then(||job.info.clone())
        })
    } else {None};
    if let Some(info)=changed {
        record_download(&info);
        record_history(&info);
    }
}
pub fn receive(app: &crate::tauri::AppHandle, value: &str) -> Result<(), String> {
    let result = receive_inner(app, value);
    if let Err(error) = &result {
        let state = app.state::<Downloads>();
        if let Ok(mut jobs) = state.0.lock() {
            if jobs.len() < 32 {
                jobs.push(Job {
                    info: Download {
                        id: uuid::Uuid::new_v4().to_string(),
                        domain: String::new(),
                        mod_id: 0,
                        file_id: 0,
                        game_id: None,
                        name: "Nexus Mods".into(),
                        status: "error".into(),
                        received: 0, speed: None,
                        total: None,
                        error: Some(error.clone()),
                        requirements: None,
                        auto_install: false,
                        mod_entry_id: None,
                        collection: None,
                    },
                    request: None,
                    cancel: Arc::new(AtomicBool::new(false)),
                    batch: None,
                    collection: None,
                });
            }
        }
        let _ = app.emit("nexus-download-request", "");
    }
    result
}
fn receive_inner(app: &crate::tauri::AppHandle, value: &str) -> Result<(), String> {
    // Collection links open the collection page, over Mods, on the owning game.
    if value.starts_with("nxm://") {
        if let Ok(col) = super::nexus_collections::parse_reference(value) {
            let _ = app.emit("nexus-collection-request", value.to_string());
            if let Some(dom) = col.domain.as_deref() {
                if let Some((dir, host_id)) = crate::nxm_ipc::resolve_domain_target(dom) {
                    crate::nxm_ipc::notify_host_navigation(
                        "nexus",
                        Some(&dir),
                        host_id.as_deref(),
                        "mods",
                    );
                } else {
                    crate::nxm_ipc::notify_host_navigation("nexus", None, None, "mods");
                }
            } else {
                crate::nxm_ipc::notify_host_navigation("nexus", None, None, "mods");
            }
            crate::tauri::request_category_redirect(None, "mods");
            return Ok(());
        }
    }
    let request = nxm::parse(value)?;
    let workspace = super::nexus_local::workspace()?;
    let matches: Vec<_> = workspace
        .games
        .iter()
        .filter(|g| game_matches_domain(g, &request.domain))
        .collect();
    let game_id = if matches.len() == 1 {
        Some(matches[0].id.clone())
    } else {
        None
    };
    let nav_target = if matches.len() == 1 {
        game_host_target(matches[0])
    } else if matches.is_empty() {
        crate::nxm_ipc::resolve_domain_target(&request.domain)
    } else {
        None
    };
    let id = uuid::Uuid::new_v4().to_string();
    let state = app.state::<Downloads>();
    let mut jobs = state.0.lock().map_err(|_| "Fila Nexus indisponível.")?;
    // Match only the exact file the user selected, preserving their chosen installation.
    if let Some(job) = jobs.iter_mut().find(|j| {
        (j.info.status == "authorizing" || is_stopped(&j.info) && j.info.game_id.is_some())
            && same_file(&j.info, &request.domain, request.mod_id, request.file_id)
    }) {
        let id = job.info.id.clone();
        let game_id = job
            .info
            .game_id
            .clone()
            .ok_or("Instalação Nexus ausente.")?;
        let domain = request.domain.clone();
        job.request = Some(request);
        job.info.status = "waiting".into();
        job.info.error = None;
        drop(jobs);
        let auth_nav = workspace
            .games
            .iter()
            .find(|g| g.id == game_id)
            .and_then(game_host_target)
            .or(nav_target);
        if let Some((dir, host_id)) = auth_nav {
            crate::nxm_ipc::notify_host_navigation("nexus", Some(&dir), host_id.as_deref(), "downloads");
        } else {
            crate::nxm_ipc::notify_host_navigation("nexus", None, None, "downloads");
        }
        crate::tauri::request_category_redirect(Some(&game_id), "downloads");
        begin(app.clone(), id, game_id)?;
        let _ = app.emit("nexus-download-request", &domain);
        return Ok(());
    }
    if let Some(existing) = jobs.iter().find(|j| {
        j.info.domain == request.domain
            && j.info.mod_id == request.mod_id
            && j.info.file_id == request.file_id
            && is_active(&j.info.status)
    }) {
        let owner = existing.info.game_id.clone().or(game_id);
        drop(jobs);
        let target = owner.as_deref()
            .and_then(|id| workspace.games.iter().find(|game| game.id == id))
            .and_then(game_host_target)
            .or(nav_target);
        if let Some((dir, host_id)) = target {
            crate::nxm_ipc::notify_host_navigation("nexus", Some(&dir), host_id.as_deref(), "downloads");
        }
        crate::tauri::request_category_redirect(owner.as_deref(), "downloads");
        return Ok(());
    }
    if jobs.len() >= 32 {
        prune_jobs(&mut jobs);
    }
    if jobs.len() >= 32 {
        return Err("Fila Nexus cheia. Aguarde os downloads atuais.".into());
    }
    let domain = request.domain.clone();
    jobs.push(Job {
        info: Download {
            id: id.clone(),
            domain: domain.clone(),
            mod_id: request.mod_id,
            file_id: request.file_id,
            game_id: game_id.clone(),
            name: format!("Mod {} · arquivo {}", request.mod_id, request.file_id),
            status: "waiting".into(),
            received: 0, speed: None,
            total: None,
            error: None,
            requirements: None,
            auto_install: false,
            mod_entry_id: None,
            collection: None,
        },
        request: Some(request),
        cancel: Arc::new(AtomicBool::new(false)),
        batch: None,
        collection: None,
    });
    drop(jobs);
    if let Some((dir, host_id)) = nav_target {
        crate::nxm_ipc::notify_host_navigation("nexus", Some(&dir), host_id.as_deref(), "downloads");
    } else {
        crate::nxm_ipc::notify_host_navigation("nexus", None, None, "downloads");
    }
    crate::tauri::request_category_redirect(game_id.as_deref(), "downloads");
    let _ = app.emit("nexus-download-request", &domain);
    if let Some(game_id) = game_id {
        begin(app.clone(), id, game_id)?;
    }
    Ok(())
}
fn begin(app: crate::tauri::AppHandle, id: String, game_id: String) -> Result<(), String> {
    let workspace = super::nexus_local::workspace()?;
    let game = workspace
        .games
        .iter()
        .find(|g| g.id == game_id)
        .ok_or("Adicione o jogo à biblioteca Nexus antes de baixar.")?;
    let state = app.state::<Downloads>();
    let mut jobs = state.0.lock().map_err(|_| "Fila Nexus indisponível.")?;
    let job = jobs
        .iter_mut()
        .find(|j| j.info.id == id)
        .ok_or("Download não encontrado.")?;
    if job.info.status != "waiting" {
        return Err("Este download já foi processado.".into());
    }
    if !game_matches_domain(game, &job.info.domain) {
        return Err("O arquivo pertence a outro jogo Nexus.".into());
    }
    // Kept, so that a download the person stopped goes on without another visit to the site.
    let request = job
        .request
        .clone()
        .ok_or("Autorização de download indisponível.")?;
    job.cancel = Arc::new(AtomicBool::new(false));
    job.info.game_id = Some(game_id.clone());
    job.info.status = "downloading".into();
    let cancel = job.cancel.clone();
    let diagnostic = job.info.clone();
    drop(jobs);
    record_download(&diagnostic);
    let _ = app.emit("nexus-download-updated", ());
    advance_after_capture(&app);
    crate::tauri::async_runtime::spawn(async move {
        let result = transfer(&app, &id, &game_id, request, &cancel).await;
        if result.is_err() && !cancel.load(Ordering::Relaxed) {
            // The next attempt asks for a new authorization.
            if let Ok(mut jobs) = app.state::<Downloads>().0.lock() {
                jobs.iter_mut().filter(|job| job.info.id == id).for_each(|job| job.request = None);
            }
        }
        update(&app, &id, |info| {
            info.speed = None;
            match result {
                Ok(()) => info.status = if info.auto_install { "installed" } else { "imported" }.into(),
                Err(_) if cancel.load(Ordering::Relaxed) => {
                    info.status = if info.received > 0 { "paused" } else { "cancelled" }.into();
                }
                Err(error) => {
                    info.status = "error".into();
                    info.error = Some(error);
                }
            }
        });
        let _ = app.emit("nexus-download-updated", ());
    });
    Ok(())
}
async fn transfer(
    app: &crate::tauri::AppHandle,
    id: &str,
    game_id: &str,
    request: nxm::Request,
    cancel: &AtomicBool,
) -> Result<(), String> {
    cancelled(cancel)?;
    request.check_expiry()?;
    let account = responsive(super::nexus_account::load_nexus_account(), cancel)
        .await?
        .ok_or("Conecte sua conta na aba Conta Nexus.")?;
    if request.user_id.is_some_and(|u| u != account.user_id) {
        return Err("Este link foi autorizado para outra conta Nexus. Use a mesma conta no navegador e no launcher.".into());
    }
    if request.key.is_none() && !account.is_premium {
        return Err("Na conta gratuita, clique em Mod Manager Download no site para autorizar este arquivo.".into());
    }
    let requirements = responsive(
        async { Ok(super::nexus_catalog::requirements_for_file(&request.domain, request.mod_id, Some(request.file_id)).await) },
        cancel,
    )
    .await?;
    update(app, id, |info| {
        info.requirements = Some(requirements.clone())
    });
    let file = responsive(
        super::nexus_account::metadata(&format!(
            "games/{}/mods/{}/files/{}.json",
            request.domain, request.mod_id, request.file_id
        )),
        cancel,
    )
    .await?;
    let filename = file["file_name"]
        .as_str()
        .ok_or("Nome de arquivo Nexus ausente.")?;
    let mod_info = responsive(super::nexus_account::metadata(&format!("games/{}/mods/{}.json", request.domain, request.mod_id)), cancel).await?;
    if filename.len() > 240
        || filename.contains(['/', '\\', '\0', '\n', '\r'])
        || !super::nexus_archive::supported_filename(filename)
    {
        return Err("Formato de arquivo de mod não suportado.".into());
    }
    let expected_size = file["size_in_bytes"].as_u64().filter(|size| *size > 0);
    cancelled(cancel)?;
    request.check_expiry()?;
    let url = file_address(&request, cancel).await?;
    // This client has no API-key headers. Redirects remain on Nexus HTTPS hosts.
    let client = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(30))
        // Only a stalled transfer fails; large files may take hours on free accounts.
        .read_timeout(Duration::from_secs(60))
        .redirect(reqwest::redirect::Policy::custom(|attempt| {
            if attempt.previous().len() >= 5 || !nxm::trusted_download(attempt.url()) {
                attempt.stop()
            } else {
                attempt.follow()
            }
        }))
        .build()
        .map_err(|_| "Falha ao iniciar download.")?;
    let mut auto_install = false;
    update(app, id, |info| auto_install = info.auto_install);
    let partial = Partial::prepare(&downloads_folder(game_id)?, About {
        domain: request.domain.clone(),
        mod_id: request.mod_id,
        file_id: request.file_id,
        name: filename.into(),
        total: expected_size,
        auto_install,
    })?;
    let mut output = partial.open()?;
    let kept = partial.received();
    let path = partial.path();
    super::nexus_space::ensure(&path, expected_size.unwrap_or(0).saturating_sub(kept))?;
    update(app, id, |info| {
        info.name = filename.into();
        info.total = expected_size;
        info.received = kept;
    });
    let received = receive_file(app, id, &client, url, &request, &mut output, cancel).await?;
    output
        .sync_all()
        .map_err(|_| "Não foi possível concluir o arquivo.")?;
    drop(output);
    {
        let state = app.state::<Downloads>();
        let mut jobs = state.0.lock().map_err(|_| "Fila Nexus indisponível.")?;
        cancelled(cancel)?;
        let job = jobs
            .iter_mut()
            .find(|j| j.info.id == id)
            .ok_or("Download não encontrado.")?;
        job.info.received = received;
        job.info.speed = None;
        job.info.status = "importing".into();
    }
    // Parts of different moments, and maybe servers: the whole is checked. When the site cannot
    // answer, the package still has its own checks.
    let matches = super::nexus_download_watch::matches_md5(&path, &request.domain, request.mod_id, request.file_id);
    if kept > 0 && matches!(matches.await, Ok(false)) {
        discard_partial(game_id, &request.domain, request.mod_id, request.file_id);
        update(app, id, |info| info.received = 0);
        return Err("O arquivo recebido não corresponde ao do Nexus. Baixe de novo.".into());
    }
    let source = super::nexus_local::NexusSource {
        name: mod_info["name"].as_str().unwrap_or_default().into(),
        version: file["version"].as_str().unwrap_or_default().into(),
        domain: request.domain.clone(),
        mod_id: request.mod_id,
        file_id: request.file_id,
        requirements,
    };
    finish_import(app, id, game_id, &path, source).await?;
    Ok(())
}
/// The address that the site gives for an authorized file.
async fn file_address(request: &nxm::Request, cancel: &AtomicBool) -> Result<reqwest::Url, String> {
    let links = responsive(super::nexus_account::metadata(&request.download_endpoint()), cancel).await?;
    let addresses = links.as_array().into_iter().flatten().filter_map(|item| item["URI"].as_str());
    addresses
        .filter_map(|address| reqwest::Url::parse(address).ok())
        .find(nxm::trusted_download)
        .ok_or_else(|| "O Nexus não forneceu um endereço HTTPS de download compatível.".into())
}

/// The addresses of the servers expire before the authorization of a long download: each one that
/// brought something is followed by another.
async fn receive_file(
    app: &crate::tauri::AppHandle,
    id: &str,
    client: &reqwest::Client,
    mut url: reqwest::Url,
    request: &nxm::Request,
    output: &mut fs::File,
    cancel: &AtomicBool,
) -> Result<u64, String> {
    let length = |output: &fs::File| output.metadata().map_or(0, |data| data.len());
    let mut total = None;
    update(app, id, |info| total = info.total);
    let mut renewed = None;
    loop {
        let mut meter = super::nexus_speed::Meter::default();
        let mut reported = Instant::now();
        meter.record(length(output), reported);
        let source = Source { client, url: url.clone(), total };
        let result = fetch(source, output, &WAITS, cancel, |event| match event {
            Event::Received(received) if reported.elapsed() > Duration::from_millis(200) => {
                reported = Instant::now();
                let speed = meter.record(received, reported);
                update(app, id, |info| (info.received, info.speed) = (received, speed));
            }
            Event::Received(_) => {}
            Event::Reconnecting => {
                meter = Default::default();
                update(app, id, |info| info.speed = None);
            }
        })
        .await;
        let received = length(output);
        update(app, id, |info| info.received = received);
        match result {
            Ok(received) => return Ok(received),
            Err(Failure::Other(error)) => return Err(error),
            Err(Failure::Refused) if renewed != Some(received) && request.check_expiry().is_ok() => {
                renewed = Some(received);
                url = file_address(request, cancel).await?;
            }
            Err(Failure::Refused) => return Err("O link deste download venceu. Autorize o arquivo de novo.".into()),
        }
    }
}

fn discard_partial(game_id: &str, domain: &str, mod_id: u64, file_id: u64) {
    if let Ok(downloads) = downloads_folder(game_id) {
        Partial::discard(&downloads, domain, mod_id, file_id);
    }
}

/// Puts back in the queue what an earlier session of the program left halfway.
pub fn restore_stopped(app: &crate::tauri::AppHandle, game_id: &str) {
    let partials = downloads_folder(game_id).map(|folder| Partial::list(&folder)).unwrap_or_default();
    let state = app.state::<Downloads>();
    let Ok(mut jobs) = state.0.lock() else { return };
    for partial in partials {
        let (received, about) = (partial.received(), partial.about);
        if jobs.iter().any(|job| same_file(&job.info, &about.domain, about.mod_id, about.file_id)) { continue; }
        jobs.push(Job {
            info: Download {
                id: uuid::Uuid::new_v4().to_string(),
                domain: about.domain, mod_id: about.mod_id, file_id: about.file_id,
                game_id: Some(game_id.into()),
                name: about.name,
                status: "paused".into(), received, speed: None, total: about.total, error: None, requirements: None,
                auto_install: about.auto_install, mod_entry_id: None, collection: None,
            },
            request: None,
            cancel: Arc::new(AtomicBool::new(false)),
            batch: None,
            collection: None,
        });
    }
}

pub async fn request_nexus_dependency(
    app: crate::tauri::AppHandle,
    game_id: String,
    game_domain: String,
    mod_id: u64,
    file_id: u64,
) -> Result<Option<String>, String> {
    prepare_download(app, game_id, game_domain, mod_id, file_id, None).await
}
async fn prepare_download(
    app: crate::tauri::AppHandle,
    game_id: String,
    game_domain: String,
    mod_id: u64,
    file_id: u64,
    batch: Option<String>,
) -> Result<Option<String>, String> {
    super::nexus_catalog::domain(&game_domain)?;
    if mod_id == 0 || file_id == 0 {
        return Err("Arquivo Nexus inválido.".into());
    }
    let workspace = super::nexus_local::workspace()?;
    let game = workspace
        .games
        .iter()
        .find(|g| g.id == game_id)
        .ok_or("Jogo não encontrado.")?;
    if game.nexus_domain != game_domain {
        return Err("A dependência pertence a outro jogo Nexus.".into());
    }
    if game.running {
        return Err("Feche o jogo antes de instalar dependências.".into());
    }
    if batch.is_none() && game.adapter.is_empty() {
        return Err("Instalação automática indisponível para este jogo.".into());
    }
    if batch.is_none() && game.mods.iter().any(|m| {
        m.installed
            && m.enabled
            && m.nexus_source
                .as_ref()
                .is_some_and(|s| s.domain == game_domain && s.mod_id == mod_id)
    }) {
        return Err("Esta dependência já está instalada e ativa.".into());
    }
    let account = super::nexus_account::load_nexus_account()
        .await?
        .ok_or("Conecte sua conta Nexus.")?;
    let details = super::nexus_catalog::get_nexus_catalog_mod(game_domain.clone(), mod_id, Some(file_id)).await?;
    let file = details
        .files
        .iter()
        .find(|f| f.file_id == file_id)
        .ok_or("Arquivo não disponível para download.")?;
    if !super::nexus_archive::supported_filename(&file.file_name) {
        return Err("Este arquivo não é um pacote ou mod reconhecido.".into());
    }
    let id = uuid::Uuid::new_v4().to_string();
    {
        let state = app.state::<Downloads>();
        let mut jobs = state.0.lock().map_err(|_| "Fila Nexus indisponível.")?;
        if jobs.iter().any(|j| {
            j.info.domain == game_domain
                && j.info.mod_id == mod_id
                && j.info.file_id == file_id
                && is_active(&j.info.status)
        }) {
            return Err("Esta dependência já está na fila de instalação.".into());
        }
        jobs.retain(|j| !(is_stopped(&j.info) && same_file(&j.info, &game_domain, mod_id, file_id)));
        if jobs.len() >= 32 {
            prune_jobs(&mut jobs);
        }
        if jobs.len() >= 32 {
            return Err("Fila Nexus cheia.".into());
        }
        jobs.push(Job {
            info: Download {
                id: id.clone(),
                domain: game_domain.clone(),
                mod_id,
                file_id,
                game_id: Some(game_id.clone()),
                name: file.name.clone(),
                status: if batch.is_some() {
                    "preparing"
                } else if account.is_premium {
                    "waiting"
                } else {
                    "authorizing"
                }
                .into(),
                received: 0, speed: None,
                total: None,
                error: None,
                requirements: Some(details.requirements),
                auto_install: batch.is_none(),
                mod_entry_id: None,
                collection: None,
            },
            request: if account.is_premium {
                Some(nxm::parse(&format!(
                    "nxm://{game_domain}/mods/{mod_id}/files/{file_id}"
                ))?)
            } else {
                None
            },
            cancel: Arc::new(AtomicBool::new(false)),
            batch: batch.clone(),
            collection: None,
        });
    }
    let _ = app.emit("nexus-download-updated", ());
    if batch.is_some() {
        Ok(None)
    } else if account.is_premium {
        begin(app, id, game_id)?;
        Ok(None)
    } else {
        let _ = register_for_external_browser().await;
        let url = format!("https://www.nexusmods.com/{game_domain}/mods/{mod_id}?tab=files&file_id={file_id}&nmm=1");
        let result = open_authorizing(&app, &id, &url);
        result.map(|_| None)
    }
}
/// Imports a complete archive for a queued job and installs it when requested.
async fn finish_import(app: &crate::tauri::AppHandle, id: &str, game_id: &str, path: &std::path::Path, source: super::nexus_local::NexusSource) -> Result<(), String> {
    let workspace = super::nexus_local::import_archive(
        game_id.into(),
        path.to_string_lossy().into(),
        Some(source),
    )
    .await?;
    let mod_id = workspace
        .games
        .iter()
        .find(|g| g.id == game_id)
        .and_then(|g| g.mods.last())
        .ok_or("Mod importado não encontrado.")?
        .id
        .clone();
    let mut file = None;
    update(app, id, |info| file = Some((info.domain.clone(), info.mod_id, info.file_id)));
    if let Some((domain, mod_id, file_id)) = file {
        discard_partial(game_id, &domain, mod_id, file_id);
    }
    let mut auto_install = false;
    update(app, id, |info| {
        info.mod_entry_id = Some(mod_id.clone());
        auto_install = info.auto_install;
    });
    let link = app.state::<Downloads>().0.lock().ok().and_then(|jobs| jobs.iter().find(|job| job.info.id == id).and_then(|job| job.collection.clone()));
    super::nexus_busy::long(install_imported(app, id, game_id, mod_id, auto_install, link)).await
}

async fn install_imported(
    app: &crate::tauri::AppHandle,
    id: &str,
    game_id: &str,
    mod_id: String,
    auto_install: bool,
    link: Option<CollectionLink>,
) -> Result<(), String> {
    if let (true, Some(link)) = (auto_install, link) {
        return install_curated(app, id, game_id, &mod_id, &link).await;
    }
    if !auto_install {
        // Converts and reads the package now, so that "Install" answers at once. What is wrong
        // with it is told there.
        let _ = super::nexus_local::plan_nexus_installation(game_id.into(), mod_id, None).await;
        return Ok(());
    }
    let plan =
        super::nexus_local::plan_nexus_installation(game_id.into(), mod_id.clone(), None)
            .await?;
    if plan.fomod.is_some() {
        // Interactive installers stay imported until the user confirms the choices in Mods.
        update(app, id, |info| info.auto_install = false);
        return Ok(());
    }
    update(app, id, |info| info.status = "installing".into());
    super::nexus_local::install_nexus_mod(game_id.into(), mod_id, None)
        .await
        .map_err(|e| format!("Arquivo importado, mas a instalação falhou: {e}"))?;
    Ok(())
}

/// Installs a collection file with the curator's data: Vortex mod type as a
/// fallback destination and FOMOD choices matched by name. Anything that
/// cannot be reproduced exactly stays imported for the user to finish.
async fn install_curated(app: &crate::tauri::AppHandle, id: &str, game_id: &str, mod_id: &str, link: &CollectionLink) -> Result<(), String> {
    let keep_imported = |note: &str| {
        let note = note.to_string();
        update(app, id, |info| { info.auto_install = false; info.error = Some(note); });
    };
    let mut plan = super::nexus_local::plan_nexus_installation(game_id.into(), mod_id.into(), None).await;
    let unrecognized = plan.as_ref().map_or(true, |p| p.fomod.is_none() && (!p.issues.is_empty() || p.files.is_empty()));
    if let (true, Some(kind)) = (unrecognized, link.curated.mod_type.clone()) {
        let (game, item) = (game_id.to_string(), mod_id.to_string());
        let applied = super::nexus_collections::blocking(move || {
            let module = super::nexus_deployment::definition(&super::nexus_local::diagnostic_game(&game)?);
            let Some(destination) = module.and_then(|module| module.vortex_destination(&kind)) else { return Ok(false) };
            super::nexus_local::set_manual_root_unchecked(&game, &item, Some(super::nexus_local::ManualRoot { source: String::new(), destination }))?;
            Ok(true)
        }).await?;
        if applied { plan = super::nexus_local::plan_nexus_installation(game_id.into(), mod_id.into(), None).await; }
    }
    let plan = match plan {
        Ok(plan) => plan,
        Err(error) => { keep_imported(&format!("Importado; instalação pendente: {error}")); return Ok(()); }
    };
    let selection = match &plan.fomod {
        None => None,
        Some(installer) => match link.curated.choices.as_ref().and_then(|choices| super::nexus_collections::fomod_selection(installer, choices)) {
            Some(selection) => Some(selection),
            None => { keep_imported("Importado; confirme as opções FOMOD na janela de instalação (as escolhas da coleção não correspondem ao instalador)."); return Ok(()); }
        },
    };
    if selection.is_some() {
        let replanned = super::nexus_local::plan_nexus_installation(game_id.into(), mod_id.into(), selection.clone()).await?;
        if !replanned.issues.is_empty() { keep_imported(&replanned.issues.join("\n")); return Ok(()); }
    } else if !plan.issues.is_empty() || !plan.missing.is_empty() {
        keep_imported(&format!("Importado; instalação pendente: {}", plan.issues.iter().cloned().chain(plan.missing.iter().map(|m| format!("requisito ausente: {}", m.name))).collect::<Vec<_>>().join("; ")));
        return Ok(());
    }
    update(app, id, |info| info.status = "installing".into());
    super::nexus_local::install_nexus_mod(game_id.into(), mod_id.into(), selection)
        .await
        .map_err(|e| format!("Arquivo importado, mas a instalação falhou: {e}"))?;
    let (game, order) = (game_id.to_string(), link.order.clone());
    super::nexus_collections::blocking(move || super::nexus_local::order_collection(&game, &order)).await?;
    Ok(())
}

/// Queues the files of a collection as one batch (browser authorization one at
/// a time for free accounts; direct downloads for premium).
pub(super) async fn queue_collection(app: &crate::tauri::AppHandle, game_id: &str, domain: &str, collection: &str, items: Vec<(super::nexus_collections::CollectionMod, CollectionLink)>) -> Result<usize, String> {
    let account = super::nexus_account::load_nexus_account().await?.ok_or("Conecte sua conta Nexus.")?;
    let batch = uuid::Uuid::new_v4().to_string();
    let mut queued = 0;
    {
        let state = app.state::<Downloads>();
        let mut jobs = state.0.lock().map_err(|_| "Fila Nexus indisponível.")?;
        prune_jobs(&mut jobs);
        if jobs.len() + items.len() > 5000 { return Err("Fila Nexus cheia.".into()); }
        for (item, link) in items {
            let active = jobs.iter().any(|j| j.info.domain == domain && j.info.mod_id == item.mod_id && j.info.file_id == item.file_id
                && is_active(&j.info.status));
            if active || (!item.file_name.is_empty() && !super::nexus_archive::supported_filename(&item.file_name)) { continue; }
            jobs.push(Job {
                info: Download {
                    id: uuid::Uuid::new_v4().to_string(),
                    domain: domain.into(), mod_id: item.mod_id, file_id: item.file_id,
                    game_id: Some(game_id.into()),
                    name: if item.file_name.is_empty() { item.name.clone() } else { item.file_name.clone() },
                    status: "queued".into(), received: 0, speed: None, total: item.size, error: None, requirements: None,
                    auto_install: true, mod_entry_id: None, collection: Some(collection.into()),
                },
                request: if account.is_premium { Some(nxm::parse(&format!("nxm://{domain}/mods/{}/files/{}", item.mod_id, item.file_id))?) } else { None },
                cancel: Arc::new(AtomicBool::new(false)),
                batch: Some(batch.clone()),
                collection: Some(link),
            });
            queued += 1;
        }
    }
    advance_batch(app);
    let _ = app.emit("nexus-download-updated", ());
    Ok(queued)
}

/// Jobs waiting for the user to authorize the file on the site.
pub(super) fn authorizing_jobs(app: &crate::tauri::AppHandle) -> Vec<Download> {
    app.state::<Downloads>().0.lock().map(|jobs| jobs.iter()
        .filter(|job| job.info.status == "authorizing" && !job.cancel.load(Ordering::Relaxed))
        .map(|job| job.info.clone()).collect()).unwrap_or_default()
}

pub(super) fn fail(app: &crate::tauri::AppHandle, id: &str, error: String) {
    update(app, id, |info| { info.status = "error".into(); info.error = Some(error); });
    let _ = app.emit("nexus-download-updated", ());
}

/// A file the user saved with the site's "Slow download" (free accounts).
/// The user's file is copied, never moved, and must match the job by MD5.
pub(super) async fn import_browser_download(app: &crate::tauri::AppHandle, id: &str, path: &std::path::Path) -> Result<(), String> {
    let info = {
        let state = app.state::<Downloads>();
        let mut jobs = state.0.lock().map_err(|_| "Fila Nexus indisponível.")?;
        let job = jobs.iter_mut().find(|j| j.info.id == id).ok_or("Download não encontrado.")?;
        // Claim the job so a later nxm:// link for it is not processed twice.
        if job.info.status != "authorizing" || job.cancel.load(Ordering::Relaxed) { return Ok(()); }
        job.info.status = "verifying".into();
        job.info.clone()
    };
    let _ = app.emit("nexus-download-updated", ());
    let result = finish_browser_capture(app, &info, path).await;
    match &result {
        Ok(()) => update(app, id, |job| {
            job.status = if job.auto_install { "installed" } else { "imported" }.into();
        }),
        Err(error) => fail(app, id, error.clone()),
    }
    let _ = app.emit("nexus-download-updated", ());
    result
}

async fn finish_browser_capture(
    app: &crate::tauri::AppHandle,
    info: &Download,
    path: &std::path::Path,
) -> Result<(), String> {
    let game_id = info.game_id.clone().ok_or("Jogo do download ausente.")?;
    { let (game, name) = (game_id.clone(), path.file_name().and_then(|n| n.to_str()).unwrap_or("arquivo").to_string());
      super::nexus_collections::blocking(move || { super::nexus_reports::event(&super::nexus_local::diagnostic_game(&game)?, "INFO", "download do navegador", &name); Ok(()) }).await?; }
    super::nexus_download_watch::confirm_md5(path, &info.domain, info.mod_id, info.file_id).await?;
    let filename = path.file_name().and_then(|name| name.to_str());
    let size = fs::metadata(path).ok().map(|metadata| metadata.len());
    update(app, &info.id, |job| {
        job.status = "importing".into();
        if let Some(name) = filename {
            job.name = name.into();
        }
        job.received = size.unwrap_or_default();
        job.total = size;
    });
    if let Ok(game) = super::nexus_local::diagnostic_game(&game_id) {
        if let Some((dir, host_id)) = game_host_target(&game) {
            crate::nxm_ipc::notify_host_navigation("nexus", Some(&dir), host_id.as_deref(), "downloads");
        }
    }
    advance_after_capture(app);

    let mod_info = super::nexus_account::metadata(&format!("games/{}/mods/{}.json", info.domain, info.mod_id)).await?;
    let file = super::nexus_account::metadata(&format!("games/{}/mods/{}/files/{}.json", info.domain, info.mod_id, info.file_id)).await?;
    let requirements = super::nexus_catalog::requirements_for_file(&info.domain, info.mod_id, Some(info.file_id)).await;
    update(app, &info.id, |job| job.requirements = Some(requirements.clone()));
    let source = super::nexus_local::NexusSource {
        name: mod_info["name"].as_str().unwrap_or_default().into(),
        version: file["version"].as_str().unwrap_or_default().into(),
        domain: info.domain.clone(), mod_id: info.mod_id, file_id: info.file_id, requirements,
    };
    finish_import(app, &info.id, &game_id, path, source).await
}
#[derive(Deserialize)]
pub struct QueueFile {
    pub(super) domain: String,
    pub(super) mod_id: u64,
    pub(super) file_id: u64,
}
pub async fn queue_nexus_downloads(
    app: crate::tauri::AppHandle,
    game_id: String,
    files: Vec<QueueFile>,
) -> Result<(), String> {
    if files.is_empty() || files.len() > 16 {
        return Err("Selecione de 1 a 16 mods por fila.".into());
    }
    let mut seen = std::collections::BTreeSet::new();
    if files
        .iter()
        .any(|f| !seen.insert((f.domain.clone(), f.mod_id, f.file_id)))
    {
        return Err("Arquivo duplicado na seleção.".into());
    }
    super::nexus_account::load_nexus_account()
        .await?
        .ok_or("Conecte sua conta Nexus.")?;
    let batch = uuid::Uuid::new_v4().to_string();
    for file in files {
        if let Err(error) = prepare_download(
            app.clone(),
            game_id.clone(),
            file.domain,
            file.mod_id,
            file.file_id,
            Some(batch.clone()),
        )
        .await
        {
            if let Ok(mut jobs) = app.state::<Downloads>().0.lock() {
                jobs.retain(|j| j.batch.as_deref() != Some(&batch));
            }
            let _ = app.emit("nexus-download-updated", ());
            return Err(error);
        }
    }
    {
        let state = app.state::<Downloads>();
        let mut jobs = state.0.lock().map_err(|_| "Fila Nexus indisponível.")?;
        for job in jobs
            .iter_mut()
            .filter(|j| j.batch.as_deref() == Some(&batch))
        {
            job.info.status = "queued".into();
        }
    }
    advance_batch(&app);
    let _ = app.emit("nexus-download-updated", ());
    Ok(())
}
fn next_batch_index(jobs: &[Job]) -> Option<usize> {
    // Only the outstanding browser authorization blocks the next page.
    // Captured transfers continue in the background.
    if jobs.iter().any(|job| blocks_next_browser(&job.info)) { return None; }
    jobs.iter().position(|job| job.info.status == "queued" && !jobs.iter().any(|previous| previous.batch == job.batch && previous.info.status == "error"))
}
fn advance_after_capture(app: &crate::tauri::AppHandle) {
    let handle = app.clone();
    crate::tauri::async_runtime::spawn(async move {
        // Let the launcher display the captured/cancelled item before activating
        // the next browser page. The queue lock prevents duplicate page opens.
        tokio::time::sleep(Duration::from_millis(1500)).await;
        advance_batch(&handle);
    });
}
fn prune_jobs(jobs: &mut Vec<Job>) {
    let pending: std::collections::BTreeSet<_> = jobs
        .iter()
        .filter(|j| j.info.status == "queued")
        .filter_map(|j| j.batch.clone())
        .collect();
    jobs.retain(|j| {
        is_active(&j.info.status)
            || j.info.status == "paused"
            || j.info.status == "error"
                && j.batch
                    .as_ref()
                    .is_some_and(|group| pending.contains(group))
    });
}
// Runs in the backend so closing the selection popup does not interrupt the queue.
fn advance_batch(app: &crate::tauri::AppHandle) {
    let next = {
        let state = app.state::<Downloads>();
        let Ok(mut jobs) = state.0.lock() else {
            return;
        };
        let Some(index) = next_batch_index(&jobs) else {
            return;
        };
        let job = &mut jobs[index];
        let premium = job.request.is_some();
        job.info.status = if premium { "waiting" } else { "authorizing" }.into();
        (
            job.info.id.clone(),
            job.info.game_id.clone().unwrap_or_default(),
            premium,
            file_url(&job.info),
        )
    };
    let result = if next.2 {
        begin(app.clone(), next.0.clone(), next.1)
    } else {
        let handle=app.clone();let id=next.0.clone();
        crate::tauri::async_runtime::spawn(async move {
            let _ = register_for_external_browser().await;
            let _ = open_authorizing(&handle, &id, &next.3);
        });
        Ok(())
    };
    if let Err(error) = result {
        update(app, &next.0, |info| {
            info.status = "error".into();
            info.error = Some(error)
        });
    }
    let _ = app.emit("nexus-download-updated", ());
}

pub fn claim_waiting_for_game(
    app: &crate::tauri::AppHandle,
    game_id: &str,
    domain: &str,
) {
    if domain.is_empty() {
        return;
    }
    let Ok(workspace) = super::nexus_local::workspace() else {
        return;
    };
    let domain_matches = workspace
        .games
        .iter()
        .filter(|g| game_matches_domain(g, domain))
        .count();
    if domain_matches != 1 {
        return;
    }
    let ids: Vec<String> = {
        let state = app.state::<Downloads>();
        let Ok(jobs) = state.0.lock() else {
            return;
        };
        jobs.iter()
            .filter(|j| {
                j.info.status == "waiting"
                    && j.info.game_id.is_none()
                    && j.info.domain.eq_ignore_ascii_case(domain)
                    && j.request.is_some()
            })
            .map(|j| j.info.id.clone())
            .collect()
    };
    for id in ids {
        let _ = begin(app.clone(), id, game_id.to_string());
    }
}

pub fn list_nexus_downloads(state: crate::tauri::State<'_, Downloads>) -> Result<Vec<Download>, String> {
    Ok(state
        .0
        .lock()
        .map_err(|_| "Fila Nexus indisponível.")?
        .iter()
        .map(|j| j.info.clone())
        .collect())
}
pub fn start_nexus_download(
    app: crate::tauri::AppHandle,
    download_id: String,
    game_id: String,
) -> Result<(), String> {
    begin(app, download_id, game_id)
}

/// Opens the page of a file that waits for its authorization, or makes a stopped one go on:
/// only a free account with an expired link has to visit the site again.
pub async fn retry_nexus_download(app: crate::tauri::AppHandle, download_id: String) -> Result<(), String> {
    let find = |jobs: &[Job]| jobs.iter().position(|j| j.info.id == download_id).ok_or("Download não encontrado.");
    let (info, authorized) = {
        let state = app.state::<Downloads>();
        let jobs = state.0.lock().map_err(|_| "Fila Nexus indisponível.")?;
        let job = &jobs[find(&jobs)?];
        if job.info.status != "authorizing" && !is_stopped(&job.info) {
            return Err("Este download não está aguardando autorização.".into());
        }
        (job.info.clone(), job.request.clone().filter(|request| request.check_expiry().is_ok()))
    };
    let request = match authorized {
        Some(request) => Some(request),
        None if is_stopped(&info) => {
            let account = super::nexus_account::load_nexus_account().await?.ok_or("Conecte sua conta Nexus.")?;
            let address = format!("nxm://{}/mods/{}/files/{}", info.domain, info.mod_id, info.file_id);
            account.is_premium.then(|| nxm::parse(&address)).transpose()?
        }
        None => None,
    };
    let game_id = info.game_id.clone().filter(|_| request.is_some());
    {
        let state = app.state::<Downloads>();
        let mut jobs = state.0.lock().map_err(|_| "Fila Nexus indisponível.")?;
        if game_id.is_none() && jobs.iter().any(|j| j.info.id != download_id && blocks_next_browser(&j.info)) {
            return Err("Confirme ou cancele o arquivo atual antes de abrir outro.".into());
        }
        let index = find(&jobs)?;
        let job = &mut jobs[index];
        if job.info.status != info.status { return Ok(()); }
        job.info.status = if game_id.is_some() { "waiting" } else { "authorizing" }.into();
        job.info.error = None;
        job.request = request;
        job.cancel = Arc::new(AtomicBool::new(false));
    }
    let result = match game_id {
        Some(game_id) => begin(app.clone(), download_id.clone(), game_id).inspect_err(|error| {
            fail(&app, &download_id, error.clone());
        }),
        None => {
            let _ = register_for_external_browser().await;
            open_authorizing(&app, &download_id, &file_url(&info))
        }
    };
    let _ = app.emit("nexus-download-updated", ());
    result
}

fn open_authorizing(app: &crate::tauri::AppHandle, id: &str, url: &str) -> Result<(), String> {
    let result = {
        let state = app.state::<Downloads>();
        let jobs = state.0.lock().map_err(|_| "Fila Nexus indisponível.")?;
        if !jobs.iter().any(|job| job.info.id == id && job.info.status == "authorizing") {
            return Ok(());
        }
        super::nexus_browser::open(url)
    };
    match &result {
        Ok(()) => super::nexus_download_watch::ensure(app),
        Err(error) => {
            update(app, id, |info| {
                if info.status == "authorizing" {
                    info.status = "error".into();
                    info.error = Some(error.clone());
                }
            });
            let _ = app.emit("nexus-download-updated", ());
        }
    }
    result
}

fn blocks_next_browser(info: &Download) -> bool {
    matches!(info.status.as_str(), "authorizing" | "verifying")
        || (info.status == "waiting" && info.game_id.is_some())
}

fn file_url(info: &Download) -> String {
    format!("https://www.nexusmods.com/{}/mods/{}?tab=files&file_id={}&nmm=1",
        info.domain, info.mod_id, info.file_id)
}

pub fn cancel_nexus_download(
    app: crate::tauri::AppHandle,
    state: crate::tauri::State<'_, Downloads>,
    download_id: String,
) -> Result<(), String> {
    let mut jobs = state.0.lock().map_err(|_| "Fila Nexus indisponível.")?;
    let job = jobs.iter_mut().find(|job| job.info.id == download_id).ok_or("Download não encontrado.")?;
    let status = job.info.status.as_str();
    if !matches!(status, "queued" | "authorizing" | "waiting" | "downloading" | "paused" | "error") { return Ok(()); }
    job.cancel.store(true, Ordering::Relaxed);
    if job.info.received > 0 && !is_stopped(&job.info) && status != "error" {
        // What has arrived stays until the person takes the download off the list.
        job.info.status = if status == "downloading" { "pausing" } else { "paused" }.into();
        job.info.speed = None;
        drop(jobs);
        advance_after_capture(&app);
        let _ = app.emit("nexus-download-updated", ());
        return Ok(());
    }
    job.request = None;
    job.info.status = "cancelled".into();
    let diagnostic = job.info.clone();
    drop(jobs);
    if let Some(game_id) = diagnostic.game_id.as_deref().filter(|_| diagnostic.mod_entry_id.is_none()) {
        discard_partial(game_id, &diagnostic.domain, diagnostic.mod_id, diagnostic.file_id);
    }
    record_download(&diagnostic);
    record_history(&diagnostic);
    advance_after_capture(&app);
    let _ = app.emit("nexus-download-updated", ());
    Ok(())
}

fn write_nexus_handler(command: &str) -> Result<std::path::PathBuf, String> {
    let directory = dirs::data_dir().ok_or("Pasta de aplicativos indisponível.")?.join("applications");
    fs::create_dir_all(&directory).map_err(|_| "Não foi possível criar a pasta de aplicativos.")?;
    let path = directory.join("peligames-nxm.desktop");
    let temporary = directory.join(format!(".peligames-nxm-{}.desktop", uuid::Uuid::new_v4()));
    let text = format!("[Desktop Entry]\nType=Application\nName=PeliGames — Nexus Mods\nComment=Instalando jogos na base da humilhação\nExec={command}\nIcon=peligames\nTerminal=false\nNoDisplay=true\nMimeType=x-scheme-handler/nxm;\n");
    fs::write(&temporary, text).and_then(|_| fs::rename(&temporary, &path)).map_err(|_| "Não foi possível registrar o aplicativo.")?;
    Ok(directory)
}
/// Whether the entry sends links to this add-on, at any version, rather than to another program.
fn owned_handler(desktop: &str) -> bool {
    desktop.lines().any(|line| {
        line.starts_with("Exec=")
            && (line.ends_with(" --addon-link nexus %u")
                || line.ends_with("/nexus-service\" --nxm %u"))
    })
}
/// Updates a registration made by this add-on: package updates change the service path.
/// Never registers links the user did not ask for.
pub fn refresh_nexus_handler() -> Result<(), String> {
    let Some(path) = dirs::data_dir().map(|data| data.join("applications/peligames-nxm.desktop")) else { return Ok(()); };
    let Ok(current) = fs::read_to_string(path) else { return Ok(()); };
    let command = crate::core::pelinstall::link_command(crate::core::pelinstall::link_launcher().as_deref())?;
    if owned_handler(&current) && !current.lines().any(|line| line.strip_prefix("Exec=") == Some(command.as_str())) {
        write_nexus_handler(&command)?;
    }
    Ok(())
}
/// Before opening a Nexus page in the system browser: links come back once
/// PeliGames is registered. A loose AppImage cannot be registered, so the page
/// still opens and its download is imported by hand.
pub(super) async fn register_for_external_browser() -> Result<(), String> {
    if crate::core::pelinstall::appimage_status().is_ok_and(|status| status.appimage) {
        return Ok(());
    }
    register_nexus_handler().await
}
pub async fn register_nexus_handler() -> Result<(), String> {
    crate::tauri::async_runtime::spawn_blocking(|| {
        // A loose AppImage would register the downloaded file; links follow the installed copy.
        if crate::core::pelinstall::appimage_status().is_ok_and(|status| status.appimage) {
            return Err("Instale o PeliGames (botão Instalar) antes de usá-lo nos links Nexus.".into());
        }
        let command = crate::core::pelinstall::link_command(crate::core::pelinstall::link_launcher().as_deref())?;
        let directory = write_nexus_handler(&command)?;
        let mut command = std::process::Command::new("xdg-mime");
        let result = command.env_remove("LD_LIBRARY_PATH").env_remove("LD_PRELOAD").args(["default", "peligames-nxm.desktop", "x-scheme-handler/nxm"]).output().map_err(|_| "Instale xdg-utils para registrar os links Nexus.")?;
        if !result.status.success() { return Err("Não foi possível configurar o aplicativo padrão para links Nexus.".into()); }
        let checked = std::process::Command::new("xdg-mime").env_remove("LD_LIBRARY_PATH").env_remove("LD_PRELOAD").args(["query", "default", "x-scheme-handler/nxm"]).output().map_err(|_| "Não foi possível verificar a associação Nexus.")?;
        if !checked.status.success() || String::from_utf8_lossy(&checked.stdout).trim() != "peligames-nxm.desktop" { return Err("O sistema não confirmou o PeliGames como aplicativo padrão para links Nexus.".into()); }
        let _ = std::process::Command::new("update-desktop-database").env_remove("LD_LIBRARY_PATH").env_remove("LD_PRELOAD").arg(&directory).output();
        Ok(())
    }).await.map_err(|_| "Falha ao registrar links Nexus.")?
}

/// A download that an earlier session of the program left halfway. Gives its folder.
#[cfg(test)]
pub(crate) fn leave_partial_for_test(game_id: &str, domain: &str, mod_id: u64, file_id: u64) -> std::path::PathBuf {
    use std::io::Write;
    let about = About { domain: domain.into(), mod_id, file_id, name: "sound.zip".into(), total: Some(4 << 20), auto_install: false };
    let partial = Partial::prepare(&downloads_folder(game_id).unwrap(), about).unwrap();
    partial.open().unwrap().write_all(&vec![0; 1 << 20]).unwrap();
    partial.path().parent().unwrap().into()
}

#[cfg(test)]
pub(crate) fn clear_for_test() {
    let handle = crate::tauri::app_handle();
    let state = handle.state::<Downloads>();
    let jobs_res = state.0.lock();
    if let Ok(mut jobs) = jobs_res {
        for job in jobs.iter() {
            job.cancel.store(true, Ordering::Relaxed);
        }
        jobs.clear();
    }
}

#[cfg(test)]
mod browser_tests {
    use super::*;
    #[test]
    fn link_registration_prefers_the_launcher_and_only_replaces_its_own_entry() {
        use crate::core::pelinstall::link_command;
        let through_launcher = link_command(Some(std::path::Path::new("/opt/Peli Games/peligames"))).unwrap();
        assert_eq!(through_launcher, "/usr/bin/env \"/opt/Peli Games/peligames\" --addon-link nexus %u");
        assert!(link_command(None).unwrap().ends_with(" --nxm %u"));
        assert!(owned_handler(&format!("[Desktop Entry]\nExec={through_launcher}\n")));
        assert!(owned_handler("Exec=/usr/bin/env \"/a/nexus/0.1.14/bin/nexus-service\" --nxm %u"));
        assert!(!owned_handler("Exec=/usr/bin/env \"/opt/peligames\" %u"));
        assert!(!owned_handler("Exec=other-manager --nxm %u"));
    }
    #[test]
    fn a_downloaded_appimage_is_told_apart_from_the_installed_launcher() {
        use crate::core::pelinstall::is_appimage;
        let root = std::env::temp_dir().join(format!("peligames-nxm-image-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&root).unwrap();
        let file = |name: &str, bytes: &[u8]| {
            let path = root.join(name);
            fs::write(&path, bytes).unwrap();
            path
        };
        assert!(is_appimage(&file("PeliGames.AppImage", b"\x7fELF\x02\x01\x01\x00AI\x02\x00")));
        assert!(!is_appimage(&file("renamed.AppImage", b"\x7fELF\x02\x01\x01\x00\x00\x00\x00\x00")));
        assert!(!is_appimage(&file("peligames", b"#!/bin/sh\nexec app/AppRun\n")));
        assert!(!is_appimage(&file("empty", b"")));
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn browser_queue_advances_only_after_capture_or_cancellation() {
        let job = |status| Job {
            info: download(status),
            request: None,
            cancel: Arc::new(AtomicBool::new(false)),
            batch: Some("batch".into()),
            collection: None,
        };
        for status in ["authorizing", "waiting", "verifying", "error"] {
            assert_eq!(next_batch_index(&[job(status), job("queued")]), None, "{status}");
        }
        for status in ["downloading", "importing", "cancelled"] {
            assert_eq!(next_batch_index(&[job(status), job("queued")]), Some(1), "{status}");
        }
    }

    fn download(status: &str) -> Download {
        Download { id: "test".into(), domain: "cyberpunk2077".into(), mod_id: 4197, file_id: 1,
            game_id: Some("game".into()), name: "TweakXL".into(), status: status.into(), received: 0, speed: None,
            total: None, error: None, requirements: None, auto_install: false, mod_entry_id: None, collection: None }
    }

}
