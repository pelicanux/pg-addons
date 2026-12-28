//! Portable copies of mod data. Account keys and browser profiles never enter this format.
use super::nexus_local::{self, NexusGame, Workspace};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    io::{Read, Write},
    path::{Component, Path, PathBuf},
    sync::Mutex,
};

static OPERATIONS: Mutex<()> = Mutex::new(());
pub(super) fn migration_lock() -> Result<std::sync::MutexGuard<'static, ()>, String> { OPERATIONS.lock().map_err(|e|e.to_string()) }
static PENDING: Mutex<Option<Vec<NexusGame>>> = Mutex::new(None);
static WORKER: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
// Background copies report failures to the launcher (notification bell) through it.
static APP: std::sync::OnceLock<crate::tauri::AppHandle> = std::sync::OnceLock::new();
pub fn init(app: &crate::tauri::AppHandle) { let _ = APP.set(app.clone()); }
#[derive(Default, Serialize, Deserialize)]
pub struct BackupSettings {
    pub per_game: bool,
    #[serde(default)]
    pub game_overrides: BTreeMap<String, bool>,
    #[serde(default)]
    pub last_error: String,
    /// Last failure of each game's recovery copy, cleared when a copy succeeds.
    #[serde(default)]
    pub game_errors: BTreeMap<String, String>,
    #[serde(default, skip_deserializing)]
    pub synchronizing: bool,
}
#[derive(Serialize, Deserialize)]
struct Snapshot {
    format: u32,
    game: NexusGame,
    storage: String,
    files: BTreeMap<String, String>,
    /// Size and modification time of each storage file when it was copied, so
    /// an unchanged file is reused from the previous copy without reading it.
    #[serde(default)]
    stamps: BTreeMap<String, (u64, u128)>,
    /// Extracted profiles were left out; recovery extracts them again from the
    /// packages, so the copy takes about half the space.
    #[serde(default)]
    lean: bool,
}
#[derive(Serialize, Deserialize)]
struct Backup {
    format: u32,
    games: Vec<String>,
}
#[derive(Default, Serialize)]
pub struct Report {
    pub(crate) restored: usize,
    pub(crate) skipped: usize,
    pub(crate) warnings: Vec<String>,
    pub(crate) path: String,
}
fn error(e: impl std::fmt::Display) -> String {
    e.to_string()
}
fn game_enabled(settings: &BackupSettings, id: &str) -> bool {
    settings
        .game_overrides
        .get(id)
        .copied()
        .unwrap_or(settings.per_game)
}
fn has_installed_mods(game: &NexusGame) -> bool {
    game.mods.iter().any(|m| m.installed)
}
fn any_enabled(settings: &BackupSettings) -> bool {
    settings.per_game || settings.game_overrides.values().any(|enabled| *enabled)
}
fn settings_path() -> Result<PathBuf, String> {
    Ok(super::nexus_local::root()?.join("backup-settings.json"))
}
fn settings() -> Result<BackupSettings, String> {
    match fs::read(settings_path()?) {
        Ok(b) => {
            let mut value: BackupSettings = serde_json::from_slice(&b).map_err(error)?;
            value.synchronizing = WORKER.load(std::sync::atomic::Ordering::SeqCst);
            Ok(value)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            if let Ok(legacy) = crate::core::paths::app_path("mod-backup.json") {
                if let Ok(bytes) = fs::read(legacy) {
                    if let Ok(mut value) = serde_json::from_slice::<BackupSettings>(&bytes) {
                        value.synchronizing = WORKER.load(std::sync::atomic::Ordering::SeqCst);
                        return Ok(value);
                    }
                }
            }
            Ok(Default::default())
        }
        Err(e) => Err(error(e)),
    }
}
fn json(path: &Path, value: &impl Serialize) -> Result<(), String> {
    let temporary = path.with_extension(format!("{}.tmp", uuid::Uuid::new_v4()));
    fs::write(&temporary, serde_json::to_vec_pretty(value).map_err(error)?).map_err(error)?;
    fs::rename(&temporary, path).map_err(error)
}
fn directory(path: &Path) -> Result<(), String> {
    match fs::symlink_metadata(path) {
        Ok(m) if m.is_dir() && !m.file_type().is_symlink() => Ok(()),
        Ok(_) => Err(format!("Pasta inválida ou simbólica: {}", path.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => fs::create_dir(path).map_err(error),
        Err(e) => Err(error(e)),
    }
}
fn existing_directory(path: &Path) -> Result<(), String> {
    let meta = fs::symlink_metadata(path).map_err(error)?;
    if !meta.is_dir() || meta.file_type().is_symlink() {
        return Err(format!("Pasta inválida no backup: {}", path.display()));
    }
    Ok(())
}
fn relative(value: &str) -> Result<&Path, String> {
    let path = Path::new(value);
    if value.is_empty()
        || value.contains('\\')
        || !path.components().all(|c| matches!(c, Component::Normal(_)))
    {
        return Err("Caminho inválido no backup.".into());
    }
    Ok(path)
}
fn hash(path: &Path) -> Result<String, String> {
    let mut file = fs::File::open(path).map_err(error)?;
    let mut h = Sha256::new();
    let mut b = [0; 65536];
    loop {
        let n = file.read(&mut b).map_err(error)?;
        if n == 0 {
            break;
        }
        h.update(&b[..n]);
    }
    Ok(format!("{:x}", h.finalize()))
}
fn keep(entry: &walkdir::DirEntry) -> bool {
    let n = entry.file_name().to_string_lossy();
    // Never walk mounted game views, live process state, rollback transactions or logs.
    !matches!(
        n.as_ref(),
        "merged" | "work" | "session.pid" | "session.json"
    ) && !n.starts_with("rollback-")
        && !n.ends_with(".log")
}
/// Storage folders a copy leaves out: converted archives, loader downloads
/// (already imported into `archives/`) and logs are rebuilt or disposable; the
/// extracted profiles too in a lean copy.
fn rebuildable(rel: &Path, lean: bool) -> bool {
    let first = rel.components().next().and_then(|c| c.as_os_str().to_str()).unwrap_or("");
    matches!(first, "archive-cache" | "downloads" | "downloads-history.json" | "logs")
        || lean && first == "profiles"
}
fn stamp(meta: &fs::Metadata) -> (u64, u128) {
    let modified = meta.modified().ok().and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_nanos()).unwrap_or(0);
    (meta.len(), modified)
}
const CHANGED: &str = "Os dados mudaram durante a cópia; a recuperação anterior foi preservada. Tente novamente com o jogo fechado.";
/// Copies a file and hashes it in the same read.
fn copy_hashed(source: &Path, dest: &Path) -> Result<String, String> {
    let before = stamp(&fs::metadata(source).map_err(error)?);
    let mut input = fs::File::open(source).map_err(error)?;
    let mut output = fs::File::create(dest).map_err(error)?;
    let mut h = Sha256::new();
    let mut b = vec![0; 65536];
    let mut total = 0u64;
    loop {
        let n = input.read(&mut b).map_err(error)?;
        if n == 0 {
            break;
        }
        h.update(&b[..n]);
        output.write_all(&b[..n]).map_err(error)?;
        total += n as u64;
    }
    if total != before.0 || stamp(&fs::metadata(source).map_err(error)?) != before {
        return Err(CHANGED.into());
    }
    Ok(format!("{:x}", h.finalize()))
}
/// Storage files with their size and modification time.
fn storage_files(source: &Path, lean: bool) -> Result<Vec<(PathBuf, String, (u64, u128))>, String> {
    let mut files = Vec::new();
    if !source.exists() {
        return Ok(files);
    }
    existing_directory(source)?;
    for entry in walkdir::WalkDir::new(source)
        .follow_links(false)
        .into_iter()
        .filter_entry(|entry| keep(entry) && !entry.path().strip_prefix(source).is_ok_and(|rel| rebuildable(rel, lean)))
    {
        let entry = entry.map_err(error)?;
        let p = entry.path().strip_prefix(source).map_err(error)?;
        if p.as_os_str().is_empty() || entry.file_type().is_dir() {
            continue;
        }
        if entry.file_type().is_symlink() {
            return Err(format!(
                "Link não portátil no armazenamento: {}",
                entry.path().display()
            ));
        }
        if !entry.file_type().is_file() {
            return Err("Arquivo especial não suportado no backup.".into());
        }
        let meta = entry.metadata().map_err(error)?;
        files.push((entry.path().to_path_buf(), p.to_string_lossy().into_owned(), stamp(&meta)));
    }
    Ok(files)
}
type Copied = (BTreeMap<String, String>, BTreeMap<String, (u64, u128)>);
/// Copies the storage; a file unchanged since `previous` (its data folder and
/// record) is linked from there, or copied without hashing it again.
fn copy_tree(source: &Path, target: &Path, lean: bool, previous: Option<(&Path, &Snapshot)>) -> Result<Copied, String> {
    let (mut files, mut stamps) = (BTreeMap::new(), BTreeMap::new());
    directory(target)?;
    for (path, rel, current) in storage_files(source, lean)? {
        let dest = target.join(&rel);
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent).map_err(error)?;
        }
        let reused = previous.and_then(|(data, snapshot)| {
            let checksum = snapshot.files.get(&rel)?;
            if snapshot.stamps.get(&rel) != Some(&current) {
                return None;
            }
            let old = data.join(&rel);
            let meta = fs::symlink_metadata(&old).ok()?;
            (meta.is_file() && meta.len() == current.0).then_some((old, checksum.clone()))
        });
        let checksum = match reused {
            Some((old, checksum)) => {
                fs::hard_link(&old, &dest).or_else(|_| fs::copy(&old, &dest).map(|_| ())).map_err(error)?;
                checksum
            }
            None => copy_hashed(&path, &dest)?,
        };
        files.insert(rel.clone(), checksum);
        stamps.insert(rel, current);
    }
    Ok((files, stamps))
}
fn validate_files(root: &Path, files: &BTreeMap<String, String>, verify: bool) -> Result<(), String> {
    if files.len() > 200_000 {
        return Err("Backup contém arquivos demais.".into());
    }
    existing_directory(root)?;
    for (name, expected) in files {
        let rel = relative(name)?;
        let mut path = root.to_path_buf();
        for component in rel.components() {
            path.push(component.as_os_str());
            let m = fs::symlink_metadata(&path).map_err(error)?;
            if m.file_type().is_symlink() {
                return Err("Link não permitido no backup.".into());
            }
        }
        if !path.is_file() || verify && hash(&path)? != *expected {
            return Err(format!("Backup incompleto ou alterado: {name}"));
        }
    }
    Ok(())
}
fn read_snapshot(root: &Path) -> Result<Snapshot, String> {
    read_snapshot_with(root, true)
}
/// `verify`: hash every file. A copy just written was hashed while copying, so
/// it is only checked for structure and presence.
fn read_snapshot_with(root: &Path, verify: bool) -> Result<Snapshot, String> {
    existing_directory(root)?;
    let file = root.join("snapshot.json");
    if fs::symlink_metadata(&file)
        .map_err(error)?
        .file_type()
        .is_symlink()
        || fs::metadata(&file).map_err(error)?.len() > 8 * 1024 * 1024
    {
        return Err("Registro de recuperação inválido.".into());
    }
    let snapshot: Snapshot =
        serde_json::from_slice(&fs::read(file).map_err(error)?).map_err(error)?;
    if snapshot.format != 1 {
        return Err("Formato de recuperação não suportado.".into());
    }
    uuid::Uuid::parse_str(&snapshot.game.id).map_err(error)?;
    if let Some(profile) = &snapshot.game.profile {
        uuid::Uuid::parse_str(profile).map_err(error)?;
    }
    for item in &snapshot.game.mods {
        uuid::Uuid::parse_str(&item.id).map_err(error)?;
        let p = Path::new(&item.archive)
            .strip_prefix(&snapshot.storage)
            .map_err(|_| "Pacote fora do armazenamento de recuperação.")?;
        let p = p.to_str().ok_or("Nome do pacote inválido.")?;
        relative(p)?;
        if !snapshot.files.contains_key(p) {
            return Err("Pacote ausente no backup.".into());
        }
    }
    validate_files(&root.join("data"), &snapshot.files, verify)?;
    Ok(snapshot)
}
/// Game configuration files the mods own (`AppConfig.json`, BepInEx configs),
/// as copy path → live file. A full copy refreshes the profile's file; a lean
/// one keeps them in `settings/`, which the profile rebuild copies back.
fn config_sources(game: &NexusGame, storage: &Path, lean: bool) -> Result<Vec<(String, PathBuf)>, String> {
    let Some(module) = super::nexus_deployment::definition(game) else {
        return Ok(Vec::new());
    };
    let manifest = storage.join("deployment.json");
    if !manifest.exists() {
        return Ok(Vec::new());
    }
    let value: serde_json::Value =
        serde_json::from_slice(&fs::read(manifest).map_err(error)?).map_err(error)?;
    let Some(sources) = value["sources"].as_object() else {
        return Ok(Vec::new());
    };
    let destination = super::nexus_deployment::destinations(game)?;
    let mut configs = Vec::new();
    for (key, source) in sources {
        if !super::nexus_deployment::config(&module, key) {
            continue;
        }
        let rel = if lean {
            relative(key)?;
            format!("settings/{key}")
        } else {
            let source = Path::new(source.as_str().ok_or("Fonte de configuração inválida.")?);
            let rel = source.strip_prefix(storage).map_err(error)?;
            let rel = rel.to_str().ok_or("Configuração inválida.")?;
            relative(rel)?;
            if !rel.starts_with("profiles") {
                return Err("Configuração fora do perfil.".into());
            }
            rel.to_owned()
        };
        let current = destination(key)?;
        if current.is_file() {
            configs.push((rel, current));
        }
    }
    Ok(configs)
}
fn capture_configs(configs: &[(String, PathBuf)], data: &Path, files: &mut BTreeMap<String, String>, lean: bool) -> Result<(), String> {
    for (rel, current) in configs {
        let dest = data.join(rel);
        if !lean && !dest.is_file() {
            continue;
        }
        fs::create_dir_all(dest.parent().ok_or("Configuração inválida.")?).map_err(error)?;
        // The file may be a link to the previous copy; never write through it.
        let _ = fs::remove_file(&dest);
        files.insert(rel.clone(), copy_hashed(current, &dest)?);
    }
    Ok(())
}
/// Previous copy, read without hashing its files.
fn previous_snapshot(target: &Path) -> Option<Snapshot> {
    let file = target.join("snapshot.json");
    let meta = fs::symlink_metadata(&file).ok()?;
    if !meta.is_file() || meta.len() > 8 * 1024 * 1024 {
        return None;
    }
    serde_json::from_slice::<Snapshot>(&fs::read(file).ok()?).ok().filter(|snapshot| snapshot.format == 1)
}
/// Nothing to write: same game record, same storage files and same configs.
fn unchanged(game: &NexusGame, storage: &Path, previous: &Snapshot, lean: bool) -> Result<bool, String> {
    if previous.lean != lean || previous.storage != storage.to_string_lossy()
        || serde_json::to_value(&previous.game).map_err(error)? != serde_json::to_value(game).map_err(error)? {
        return Ok(false);
    }
    let files = storage_files(storage, lean)?;
    if files.len() != previous.stamps.len() || files.iter().any(|(_, rel, current)| previous.stamps.get(rel) != Some(current)) {
        return Ok(false);
    }
    for (rel, current) in config_sources(game, storage, lean)? {
        if previous.files.get(&rel) != Some(&hash(&current)?) {
            return Ok(false);
        }
    }
    Ok(true)
}
fn write_snapshot(game: &NexusGame, target: &Path) -> Result<(), String> {
    let storage = super::nexus_profile::directory(game)?;
    let lean = super::nexus_deployment::supports(game);
    let previous = previous_snapshot(target);
    if previous.as_ref().is_some_and(|previous| unchanged(game, &storage, previous, lean).unwrap_or(false)) {
        return Ok(());
    }
    if super::nexus_profile::running(game) {
        return Err(format!(
            "Feche o jogo para atualizar sua recuperação: {}",
            game.game["name"]
        ));
    }
    write_snapshot_from(game, &storage, target, lean, previous.as_ref())
}
#[cfg(test)]
pub(crate) fn write_snapshot_for_game(game_id: &str, target: &Path) -> Result<(), String> {
    let data = nexus_local::workspace()?;
    let game = data
        .games
        .iter()
        .find(|g| g.id == game_id)
        .ok_or_else(|| "Jogo não encontrado.".to_string())?;
    write_snapshot(game, target)
}
fn write_snapshot_from(game: &NexusGame, storage: &Path, target: &Path, lean: bool, previous: Option<&Snapshot>) -> Result<(), String> {
    let stage = target.with_file_name(format!(".recovery-{}", uuid::Uuid::new_v4()));
    directory(&stage)?;
    let result = (|| {
        let old_data = target.join("data");
        let reuse = previous.filter(|_| old_data.is_dir()).map(|snapshot| (old_data.as_path(), snapshot));
        let (mut files, stamps) = copy_tree(storage, &stage.join("data"), lean, reuse)?;
        capture_configs(&config_sources(game, storage, lean)?, &stage.join("data"), &mut files, lean)?;
        json(
            &stage.join("snapshot.json"),
            &Snapshot {
                format: 1,
                game: game.clone(),
                storage: storage.to_string_lossy().into_owned(),
                files,
                stamps,
                lean,
            },
        )?;
        // Check the copy before making it the current recovery point; its files
        // were hashed while being copied.
        read_snapshot_with(&stage, false)?;
        let previous = target.with_file_name(format!(".previous-{}", uuid::Uuid::new_v4()));
        if target.exists() {
            directory(target)?;
            fs::rename(target, &previous).map_err(error)?;
        }
        if let Err(e) = fs::rename(&stage, target) {
            if previous.exists() {
                let _ = fs::rename(&previous, target);
            }
            return Err(error(e));
        }
        if previous.exists() {
            let _ = fs::remove_dir_all(previous);
        }
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_dir_all(stage);
    }
    result
}
fn game_copy(game: &NexusGame) -> Result<PathBuf, String> {
    let root = Path::new(
        game.game["directory"]
            .as_str()
            .ok_or("Pasta do jogo ausente.")?,
    );
    if !root.is_dir() {
        return Err(format!("Pasta do jogo indisponível: {}", root.display()));
    }
    let hidden = root.join(".peligames");
    directory(&hidden)?;
    Ok(hidden.join("mod-recovery"))
}
// Delete only the recovery copy; neighboring preferences and game files are preserved.
fn delete_game_copy(root: &Path) -> Result<(), String> {
    let root = fs::canonicalize(root).map_err(error)?;
    existing_directory(&root)?;
    let hidden = root.join(".peligames");
    match fs::symlink_metadata(&hidden) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(error(e)),
        Ok(_) => existing_directory(&hidden)?,
    }
    let copy = hidden.join("mod-recovery");
    match fs::symlink_metadata(&copy) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {},
        Err(e) => return Err(error(e)),
        Ok(_) => { existing_directory(&copy)?; fs::remove_dir_all(&copy).map_err(error)?; },
    }
    if fs::read_dir(&hidden).map_err(error)?.next().is_none() {
        fs::remove_dir(&hidden).map_err(error)?;
    }
    Ok(())
}
/// Coalesce writes and perform disk copies away from the webview/UI thread.
pub(super) fn schedule(data: &Workspace) {
    if !settings().is_ok_and(|s| any_enabled(&s)) {
        return;
    }
    if let Ok(mut pending) = PENDING.lock() {
        *pending = Some(data.games.clone());
    }
    use std::sync::atomic::Ordering;
    if WORKER.swap(true, Ordering::SeqCst) {
        return;
    }
    std::thread::spawn(|| loop {
        let games = {
            let mut pending = PENDING.lock().unwrap();
            match pending.take() {
                Some(g) => g,
                None => {
                    WORKER.store(false, Ordering::SeqCst);
                    break;
                }
            }
        };
        let _operation = OPERATIONS.lock().unwrap();
        let mut messages = Vec::new();
        let mut results: BTreeMap<String, Option<String>> = BTreeMap::new();
        if let Ok(current) = settings() {
            for game in games.iter().filter(|g| game_enabled(&current, &g.id) && has_installed_mods(g)) {
                match game_copy(game).and_then(|p| write_snapshot(game, &p)) {
                    Ok(()) => { results.insert(game.id.clone(), None); }
                    Err(e) => {
                        super::nexus_reports::event(game, "ERROR", "cópia de recuperação", &e);
                        if let Some(app) = APP.get() {
                            use crate::tauri::Emitter;
                            let _ = app.emit("mod-backup-error", serde_json::json!({"game": game.game["name"], "message": e}));
                        }
                        results.insert(game.id.clone(), Some(e.clone()));
                        messages.push(e);
                    }
                }
            }
        }
        if let Ok(mut s) = settings() {
            s.last_error = messages.join("\n");
            // Only games that are still copied keep an error.
            let copied: Vec<String> = games.iter().filter(|g| game_enabled(&s, &g.id) && has_installed_mods(g)).map(|g| g.id.clone()).collect();
            s.game_errors.retain(|id, _| copied.contains(id));
            for (id, result) in results {
                match result { Some(e) => { s.game_errors.insert(id, e); } None => { s.game_errors.remove(&id); } }
            }
            let _ = json(&settings_path().unwrap(), &s);
        }
    });
}
fn rebase(value: &mut serde_json::Value, old: &Path, new: &Path) {
    match value {
        serde_json::Value::String(s) => {
            if let Ok(p) = Path::new(s.as_str()).strip_prefix(old) {
                *s = if p.as_os_str().is_empty() {
                    new.to_path_buf()
                } else {
                    new.join(p)
                }
                .to_string_lossy()
                .into_owned();
            }
        }
        serde_json::Value::Array(a) => {
            for v in a {
                rebase(v, old, new)
            }
        }
        serde_json::Value::Object(o) => {
            for v in o.values_mut() {
                rebase(v, old, new)
            }
        }
        _ => {}
    }
}
// Relink only a link still pointing to its recorded, unchanged old profile. Regular or
// externally edited game files are never replaced by recovery.
pub(super) fn repair_links(
    game: &NexusGame,
    data: &Path,
    old_storage: &Path,
    new_storage: &Path,
    old_game: &Path,
    new_game: &Path,
) -> Result<(), String> {
    let pending = data.join("recovery-deployment.json");
    let manifest = if pending.is_file() {
        pending
    } else {
        data.join("deployment.json")
    };
    if !manifest.is_file() {
        return Ok(());
    }
    let value: serde_json::Value =
        serde_json::from_slice(&fs::read(manifest).map_err(error)?).map_err(error)?;
    if value["method"] != "symlink" {
        return Ok(());
    }
    let sources = value["sources"]
        .as_object()
        .ok_or("Fontes da implantação inválidas.")?;
    let targets = value["targets"]
        .as_object()
        .ok_or("Destinos da implantação inválidos.")?;
    let mut changes = Vec::new();
    let destination = super::nexus_deployment::destinations(game)?;
    for (key, source) in sources {
        let Some(source) = source.as_str() else {
            return Err("Fonte inválida.".into());
        };
        let Some(target) = targets.get(key).and_then(|v| v.as_str()) else {
            continue;
        };
        let source_rel = Path::new(source)
            .strip_prefix(old_storage)
            .map_err(|_| "Fonte fora do perfil.")?;
        relative(source_rel.to_str().ok_or("Fonte inválida.")?)?;
        if !source_rel.starts_with("profiles") {
            return Err("Fonte fora dos perfis de mods.".into());
        }
        // Prefix-based targets must wait for the user to configure this distribution.
        let Ok(target_rel) = Path::new(target).strip_prefix(old_game) else {
            continue;
        };
        relative(target_rel.to_str().ok_or("Destino inválido.")?)?;
        let dest = new_game.join(target_rel);
        let next = new_storage.join(source_rel);
        if destination(key)? != dest {
            return Err("Destino de recuperação divergente do módulo do jogo.".into());
        }
        if !fs::symlink_metadata(&dest).is_ok_and(|m| m.file_type().is_symlink()) {
            continue;
        }
        if fs::read_link(&dest).map_err(error)? != Path::new(source) {
            continue;
        }
        let mut parent = new_game.to_path_buf();
        for part in target_rel.parent().unwrap_or(Path::new("")).components() {
            parent.push(part.as_os_str());
            directory(&parent)?;
        }
        let m = fs::symlink_metadata(&next).map_err(error)?;
        if !m.is_file() || m.file_type().is_symlink() {
            return Err("Perfil recuperado inválido.".into());
        }
        if Path::new(source) == next {
            continue;
        }
        if dest.exists() && hash(&dest)? != hash(&next)? {
            return Err(format!(
                "Link modificado fora do perfil; preservado: {}",
                dest.display()
            ));
        }
        changes.push((dest, next, PathBuf::from(source)));
    }
    let mut applied: Vec<(PathBuf, PathBuf, PathBuf)> = Vec::new();
    for (dest, next, previous) in changes {
        let temporary = dest.with_file_name(format!(".peligames-link-{}", uuid::Uuid::new_v4()));
        let result = std::os::unix::fs::symlink(&next, &temporary)
            .and_then(|_| fs::rename(&temporary, &dest));
        if let Err(e) = result {
            let _ = fs::remove_file(&temporary);
            for (dest, _, old) in applied.iter().rev() {
                let temp = dest.with_file_name(format!(".peligames-link-{}", uuid::Uuid::new_v4()));
                if std::os::unix::fs::symlink(old, &temp).is_ok() {
                    let _ = fs::rename(&temp, dest);
                }
            }
            return Err(error(e));
        }
        applied.push((dest, next, previous));
    }
    Ok(())
}
fn restore_game(
    source: &Path,
    directory_override: Option<&Path>,
    workspace: &mut Workspace,
) -> Result<bool, String> {
    restore_game_at(source, directory_override, workspace, None)
}
fn restore_game_at(
    source: &Path,
    directory_override: Option<&Path>,
    workspace: &mut Workspace,
    storage_override: Option<&Path>,
) -> Result<bool, String> {
    let mut snapshot = read_snapshot(source)?;
    let old_game = PathBuf::from(
        snapshot.game.game["directory"]
            .as_str()
            .ok_or("Pasta original ausente.")?,
    );
    let new_game = directory_override.unwrap_or(&old_game);
    if workspace
        .games
        .iter()
        .any(|g| g.id == snapshot.game.id || g.game["directory"].as_str() == new_game.to_str())
    {
        return Ok(false);
    }
    if !snapshot.game.compat_data.is_empty()
        && super::nexus_prefix::resolve(Path::new(&snapshot.game.compat_data)).is_err()
    {
        snapshot.game.compat_data.clear();
    }
    if !snapshot.game.proton.is_empty()
        && !Path::new(&snapshot.game.proton).join("proton").is_file()
    {
        snapshot.game.proton.clear();
    }
    if let Some(root) = directory_override {
        rebase(&mut snapshot.game.game, &old_game, root);
        // Current distribution owns its own runner/prefix; never import an obsolete home path.
        snapshot.game.compat_data.clear();
        snapshot.game.proton.clear();
    }
    super::nexus_deployment::detect(&mut snapshot.game);
    snapshot.game.game["prefix"] = snapshot.game.compat_data.clone().into();
    snapshot.game.game["proton"] = snapshot.game.proton.clone().into();
    let target = match storage_override {
        Some(p) => p.to_path_buf(),
        None => super::nexus_profile::directory(&snapshot.game)?,
    };
    if target.exists() {
        return Err("Já existe armazenamento local para este jogo; preservado.".into());
    }
    let stage = target.with_file_name(format!(".restore-{}", uuid::Uuid::new_v4()));
    directory(&stage)?;
    let result = (|| {
        // Copy only verified listed files, never arbitrary extras supplied alongside a backup.
        for name in snapshot.files.keys() {
            let rel = relative(name)?;
            let dest = stage.join(rel);
            fs::create_dir_all(dest.parent().unwrap()).map_err(error)?;
            fs::copy(source.join("data").join(rel), dest).map_err(error)?;
        }
        for item in &mut snapshot.game.mods {
            item.archive = target
                .join(
                    Path::new(&item.archive)
                        .strip_prefix(&snapshot.storage)
                        .map_err(error)?,
                )
                .to_string_lossy()
                .into_owned();
        }
        let old_manifest = stage.join("deployment.json");
        let repair_record = stage.join("recovery-deployment.json");
        if old_manifest.exists() {
            fs::copy(&old_manifest, &repair_record).map_err(error)?;
            let mut value: serde_json::Value =
                serde_json::from_slice(&fs::read(&old_manifest).map_err(error)?).map_err(error)?;
            rebase(&mut value, Path::new(&snapshot.storage), &target);
            rebase(&mut value, &old_game, new_game);
            json(&old_manifest, &value)?;
        }
        fs::rename(&stage, &target).map_err(error)?;
        // A lean copy has no extracted profile: extract it again from the packages,
        // under the same revision the deployment record points to. Without the game
        // folder (or on failure) the mods stay listed and the next apply rebuilds it.
        let mut profile_ready = true;
        if snapshot.lean {
            if let Some(revision) = snapshot.game.profile.clone() {
                let rebuilt = if new_game.is_dir() { super::nexus_deployment::rebuild_profile(&snapshot.game, &revision) } else { Err("pasta do jogo indisponível".into()) };
                if let Err(e) = rebuilt {
                    super::nexus_reports::event(&snapshot.game, "WARN", "recuperação de mods", &format!("Perfil não reconstruído ({e}); aplique os mods novamente."));
                    profile_ready = false;
                }
            }
        }
        // Relinking reads the old ownership record; the live manifest already uses this home.
        if new_game.is_dir() && profile_ready {
            if let Err(e) = repair_links(
                &snapshot.game,
                &target,
                Path::new(&snapshot.storage),
                &target,
                &old_game,
                new_game,
            ) {
                let _ = fs::remove_dir_all(&target);
                return Err(e);
            }
        }
        let _ = fs::remove_file(target.join("recovery-deployment.json"));
        // Packages retain their active state; only verified broken links were repaired.
        workspace.games.push(snapshot.game);
        Ok(true)
    })();
    if result.is_err() {
        let _ = fs::remove_dir_all(stage);
    }
    result
}
pub(super) fn recover(directory: &Path, workspace: &mut Workspace) -> Result<bool, String> {
    let local = directory.join(".peligames/mod-recovery");
    let path = if local.exists() {
        existing_directory(&directory.join(".peligames"))?;
        local
    } else {
        let preserved=preserved_recoveries()?;
        if !preserved.exists(){return Ok(false);}
        existing_directory(&preserved)?;
        let mut matches=Vec::new();
        for entry in fs::read_dir(preserved).map_err(error)? {
            let entry=entry.map_err(error)?;
            let snapshot=read_snapshot_with(&entry.path(),false)?;
            if snapshot.game.game["directory"].as_str().is_some_and(|root|Path::new(root)==directory) {
                matches.push((entry.metadata().map_err(error)?.modified().map_err(error)?,entry.path()));
            }
        }
        matches.sort_by_key(|(modified,_)|*modified);
        let Some((_,path))=matches.pop() else{return Ok(false);};
        path
    };
    let marker = read_snapshot(&path)?;
    if let Some(game) = workspace.games.iter_mut().find(|g| g.id == marker.game.id) {
        let old = PathBuf::from(game.game["directory"].as_str().unwrap_or(""));
        if old == directory || old.is_dir() {
            return Ok(false);
        }
        let mut relocated = game.clone();
        rebase(&mut relocated.game, &old, directory);
        relocated.compat_data.clear();
        relocated.proton.clear();
        let storage = super::nexus_profile::directory(&relocated)?;
        repair_links(&relocated, &storage, &storage, &storage, &old, directory)?;
        let manifest = storage.join("deployment.json");
        if manifest.exists() {
            let mut value: serde_json::Value =
                serde_json::from_slice(&fs::read(&manifest).map_err(error)?).map_err(error)?;
            rebase(&mut value, &old, directory);
            json(&manifest, &value)?;
        }
        *game = relocated;
        return Ok(true);
    }
    restore_game(&path, Some(directory), workspace)
}
/// What each game's recovery copy looks like now, shared by the game's panel
/// and the general backup settings.
#[derive(Serialize)]
pub struct GameBackupStatus {
    game_id: String,
    name: String,
    /// The copy is kept up to date (this game's choice, or the general default).
    enabled: bool,
    /// The game's own choice; `None` follows the general default.
    choice: Option<bool>,
    has_mods: bool,
    /// When the copy in the game folder was last written (Unix seconds).
    updated: Option<u64>,
    /// Bytes of the copy, measured only when one game is asked for.
    size: Option<u64>,
    error: Option<String>,
    updating: bool,
}
fn copy_size(path: &Path) -> u64 {
    walkdir::WalkDir::new(path).follow_links(false).into_iter().flatten()
        .filter(|entry| entry.file_type().is_file()).filter_map(|entry| entry.metadata().ok()).map(|meta| meta.len()).sum()
}
pub async fn nexus_backup_status(game_id: Option<String>) -> Result<Vec<GameBackupStatus>, String> {
    crate::tauri::async_runtime::spawn_blocking(move || {
        let s = settings()?;
        let data = nexus_local::workspace()?;
        let working = WORKER.load(std::sync::atomic::Ordering::SeqCst);
        Ok(data.games.iter().filter(|game| game_id.as_ref().is_none_or(|id| *id == game.id)).map(|game| {
            let copy = game.game["directory"].as_str().map(|root| Path::new(root).join(".peligames/mod-recovery"));
            let updated = copy.as_ref().and_then(|copy| fs::metadata(copy.join("snapshot.json")).ok())
                .and_then(|meta| meta.modified().ok()).and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs());
            let enabled = game_enabled(&s, &game.id);
            let has_mods = has_installed_mods(game);
            GameBackupStatus {
                game_id: game.id.clone(), name: game.game["name"].as_str().unwrap_or("").to_string(), enabled,
                choice: s.game_overrides.get(&game.id).copied(), has_mods, updated,
                size: if game_id.is_some() && updated.is_some() { copy.as_deref().map(copy_size) } else { None },
                error: s.game_errors.get(&game.id).cloned(), updating: working && enabled && has_mods,
            }
        }).collect())
    }).await.map_err(error)?
}
pub async fn load_mod_backup_settings() -> Result<BackupSettings, String> {
    settings()
}
pub async fn set_mod_backup_settings(per_game: bool) -> Result<BackupSettings, String> {
    crate::tauri::async_runtime::spawn_blocking(move || {
        let _op = OPERATIONS.lock().map_err(error)?;
        let mut s = settings()?;
        s.per_game = per_game;
        s.last_error.clear();
        s.synchronizing = false;
        json(&settings_path()?, &s)?;
        drop(_op);
        {
            let _lock = nexus_local::STORAGE.lock().map_err(error)?;
            schedule(&nexus_local::load()?);
        }
        Ok(s)
    })
    .await
    .map_err(error)?
}
pub async fn set_nexus_game_backup(
    game_id: String,
    enabled: bool,
) -> Result<BackupSettings, String> {
    crate::tauri::async_runtime::spawn_blocking(move || {
        let _op = OPERATIONS.lock().map_err(error)?;
        let _lock = nexus_local::STORAGE.lock().map_err(error)?;
        let data = nexus_local::load()?;
        if !data.games.iter().any(|g| g.id == game_id) {
            return Err("Jogo não encontrado.".into());
        }
        let mut s = settings()?;
        if !enabled { s.game_errors.remove(&game_id); }
        s.game_overrides.insert(game_id, enabled);
        s.last_error.clear();
        json(&settings_path()?, &s)?;
        drop(_op);
        schedule(&data);
        Ok(s)
    })
    .await
    .map_err(error)?
}
pub async fn delete_nexus_game_backup(game_id: String) -> Result<BackupSettings, String> {
    crate::tauri::async_runtime::spawn_blocking(move || {
        let _op = OPERATIONS.lock().map_err(error)?;
        let _lock = nexus_local::STORAGE.lock().map_err(error)?;
        let data = nexus_local::load()?;
        let game = data.games.iter().find(|g| g.id == game_id).ok_or("Jogo não encontrado.")?;
        let root = Path::new(game.game["directory"].as_str().ok_or("Pasta do jogo ausente.")?);
        // Save the explicit override before deletion so queued copies cannot recreate it.
        let mut s = settings()?;
        s.game_errors.remove(&game_id);
        s.game_overrides.insert(game_id, false);
        s.last_error.clear();
        json(&settings_path()?, &s)?;
        delete_game_copy(root)?;
        Ok(s)
    }).await.map_err(error)?
}

fn preserved_recoveries() -> Result<PathBuf,String> {
    Ok(super::nexus_local::root()?.join("mod-recovery-preserved"))
}
pub(super) fn preserve_recovery(game:&NexusGame)->Result<(),String>{
    let Some(root)=game.game["directory"].as_str() else{return Ok(());};
    let source=Path::new(root).join(".peligames/mod-recovery");
    if !source.try_exists().map_err(error)? {return Ok(());}
    let parent=preserved_recoveries()?;
    fs::create_dir_all(&parent).map_err(error)?;
    preserve_recovery_at(&source,&parent)?;
    Ok(())
}
fn preserve_recovery_at(source:&Path,parent:&Path)->Result<PathBuf,String>{
    let snapshot=read_snapshot(source)?;
    let stage=staging(parent)?;
    copy_tree(&source.join("data"),&stage.0.join("data"),false,None)?;
    json(&stage.0.join("snapshot.json"),&snapshot)?;
    read_snapshot(&stage.0)?;
    // A readable dated name; rename(2) atomically replaces the empty placeholder.
    let target=crate::core::paths::names::dated(parent,snapshot.game.game["name"].as_str().unwrap_or("jogo"),None)?;
    fs::rename(&stage.0,&target).map_err(error)?;
    Ok(target)
}
fn delete_recovery_copies(roots:&std::collections::BTreeSet<PathBuf>,preserved:&Path)->Result<(),String>{
    let mut failures=Vec::new();
    for root in roots {
        if !root.exists(){failures.push(format!("Pasta indisponível: {}",root.display()));continue;}
        if let Err(e)=delete_game_copy(root){failures.push(e);}
    }
    if let Err(e)=crate::core::bounded_logs::remove_directory(preserved){failures.push(e.to_string());}
    if !failures.is_empty(){return Err(format!("Algumas cópias não puderam ser excluídas. A recuperação automática foi desativada.\n{}",failures.join("\n")));}
    Ok(())
}
pub async fn delete_all_mod_backups()->Result<BackupSettings,String>{
    crate::tauri::async_runtime::spawn_blocking(||{
        let _op=OPERATIONS.lock().map_err(error)?;
        let _lock=nexus_local::STORAGE.lock().map_err(error)?;
        let data=nexus_local::load()?;
        let mut s=settings()?;
        // Persist disabled choices before deleting so queued workers cannot recreate copies.
        s.per_game=false;
        for enabled in s.game_overrides.values_mut(){*enabled=false;}
        for game in &data.games{s.game_overrides.insert(game.id.clone(),false);}
        s.game_errors.clear();s.last_error.clear();
        json(&settings_path()?,&s)?;
        let mut roots:std::collections::BTreeSet<_>=data.games.iter().filter_map(|game|game.game["directory"].as_str().map(PathBuf::from)).collect();
        let preserved=preserved_recoveries()?;
        // Uninstalled games may still have an original recovery on an external drive.
        // Only the confirmed backup action visits their managed recovery subfolder.
        if preserved.exists() {
            existing_directory(&preserved)?;
            for entry in fs::read_dir(&preserved).map_err(error)? {
                let snapshot=read_snapshot_with(&entry.map_err(error)?.path(),false)?;
                if let Some(root)=snapshot.game.game["directory"].as_str(){
                    if Path::new(root).is_dir(){roots.insert(PathBuf::from(root));}
                }
            }
        }
        delete_recovery_copies(&roots,&preserved)?;
        Ok(s)
    }).await.map_err(error)?
}
// Temporary staging is removed on success and on every error path.
struct Staging(PathBuf);
impl Drop for Staging {
    fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
}
fn staging(parent: &Path) -> Result<Staging, String> {
    let path = parent.join(format!(".peligames-backup-{}", uuid::Uuid::new_v4()));
    fs::create_dir(&path).map_err(error)?;
    #[cfg(unix)] {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).map_err(error)?;
    }
    Ok(Staging(path))
}
fn compress_backup(root: &Path, destination: &Path) -> Result<(), String> {
    let file = fs::OpenOptions::new().write(true).create_new(true).open(destination).map_err(error)?;
    let result = (|| {
        let mut archive = zip::ZipWriter::new(file);
        let options = zip::write::FileOptions::default().compression_method(zip::CompressionMethod::Deflated).large_file(true).unix_permissions(0o600);
        for entry in walkdir::WalkDir::new(root).follow_links(false) {
            let entry = entry.map_err(error)?;
            if entry.file_type().is_dir() { continue; }
            if !entry.file_type().is_file() { return Err("Arquivo inválido no backup.".into()); }
            let name = entry.path().strip_prefix(root).map_err(error)?.to_str().ok_or("Nome de arquivo inválido.")?.replace('\\', "/");
            relative(&name)?;
            archive.start_file(name, options).map_err(error)?;
            std::io::copy(&mut fs::File::open(entry.path()).map_err(error)?, &mut archive).map_err(error)?;
        }
        archive.finish().map_err(error)?.sync_all().map_err(error)
    })();
    if result.is_err() { let _ = fs::remove_file(destination); }
    result
}
fn extract_backup(source: &Path, target: &Path) -> Result<(), String> {
    let meta = fs::symlink_metadata(source).map_err(error)?;
    if !meta.is_file() || meta.file_type().is_symlink() { return Err("Selecione um arquivo ZIP de backup válido.".into()); }
    let mut archive = zip::ZipArchive::new(fs::File::open(source).map_err(error)?).map_err(error)?;
    if archive.len() > 200_000 { return Err("Backup contém arquivos demais.".into()); }
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).map_err(error)?;
        let name = entry.name().trim_end_matches('/');
        let path = relative(name)?;
        // Reject symlinks/devices and unexpected payloads before writing anything.
        if entry.unix_mode().is_some_and(|mode| !matches!(mode & 0o170000, 0 | 0o100000 | 0o040000)) {
            return Err("Links e arquivos especiais não são permitidos no backup.".into());
        }
        if name != "backup.json" && !path.starts_with("Nexus") && !path.starts_with("DLSSNR") {
            return Err("Conteúdo estranho ao backup Nexus.".into());
        }
        // Old backups may contain DLSSNR; it is intentionally ignored.
        if path.starts_with("DLSSNR") { continue; }
        let dest = target.join(path);
        if entry.is_dir() { fs::create_dir_all(&dest).map_err(error)?; continue; }
        fs::create_dir_all(dest.parent().ok_or("Caminho inválido.")?).map_err(error)?;
        let mut file = fs::OpenOptions::new().write(true).create_new(true).open(&dest).map_err(error)?;
        let copied = std::io::copy(&mut entry, &mut file).map_err(error)?;
        if copied != entry.size() { return Err("ZIP incompleto.".into()); }
    }
    Ok(())
}
pub async fn create_mod_backup(destination: String) -> Result<Report, String> {
    crate::tauri::async_runtime::spawn_blocking(move || {
        let _op = OPERATIONS.lock().map_err(error)?;
        let _lock = nexus_local::STORAGE.lock().map_err(error)?;
        let data = nexus_local::load()?;
        let eligible: Vec<_> = data.games.iter().filter(|g| has_installed_mods(g)).collect();
        if eligible.is_empty() { return Err("Nenhum jogo com mods Nexus instalados para fazer backup.".into()); }
        let parent = fs::canonicalize(&destination).map_err(error)?;
        let mods = crate::core::paths::app_path("Mod")?;
        let addon_storage = super::nexus_local::root()?;
        if parent.starts_with(&mods) || parent.starts_with(&addon_storage) {
            return Err("Salve o backup fora do armazenamento de mods.".into());
        }
        let stage = staging(&parent)?;
        directory(&stage.0.join("Nexus"))?;
        let mut games = Vec::new();
        for game in eligible {
            let storage = super::nexus_storage::directory(game)?;
            let folder = storage.file_name().and_then(|n| n.to_str()).ok_or("Pasta do jogo inválida.")?.to_owned();
            write_snapshot(game, &stage.0.join("Nexus").join(&folder))?;
            games.push(folder);
        }
        json(&stage.0.join("backup.json"), &Backup { format: 2, games })?;
        // `peligames-mods-<date>.zip`: the name is reserved, then written with create_new.
        let target = crate::core::paths::names::dated(&parent, "PeliGames mods", Some("zip"))?;
        fs::remove_file(&target).map_err(error)?;
        compress_backup(&stage.0, &target)?;
        Ok(Report { path: target.to_string_lossy().into_owned(), ..Default::default() })
    }).await.map_err(error)?
}
pub async fn restore_mod_backup(source: String) -> Result<Report, String> {
    crate::tauri::async_runtime::spawn_blocking(move || {
        let _op = OPERATIONS.lock().map_err(error)?;
        let _lock = nexus_local::STORAGE.lock().map_err(error)?;
        let source = PathBuf::from(source);
        // Preserve compatibility with previously exported directory backups.
        let stage;
        let root = if source.is_dir() { source } else {
            let cache=crate::core::paths::app_path("cache/imports")?;
            fs::create_dir_all(&cache).map_err(error)?;
            stage = staging(&cache)?;
            extract_backup(&source, &stage.0)?;
            stage.0.clone()
        };
        existing_directory(&root)?; existing_directory(&root.join("Nexus"))?;
        let manifest = root.join("backup.json");
        let meta = fs::symlink_metadata(&manifest).map_err(error)?;
        if !meta.is_file() || meta.file_type().is_symlink() || meta.len() > 32 * 1024 * 1024 { return Err("Backup inválido.".into()); }
        let backup: Backup = serde_json::from_slice(&fs::read(manifest).map_err(error)?).map_err(error)?;
        if ![1,2].contains(&backup.format) { return Err("Formato de backup não suportado.".into()); }
        // Validate every game and every checksum before restoring the first one.
        for folder in &backup.games {
            let path = relative(folder)?;
            if path.components().count() != 1 { return Err("Pasta de jogo inválida.".into()); }
            let snapshot = read_snapshot(&root.join("Nexus").join(path))?;
            uuid::Uuid::parse_str(&snapshot.game.id).map_err(error)?;
            if folder != &snapshot.game.id && !folder.ends_with(&format!("--{}", snapshot.game.id)) {
                return Err("Identificador divergente no backup.".into());
            }
        }
        let mut data = nexus_local::load()?; let mut report = Report::default();
        for folder in backup.games {
            let before = data.games.len();
            match restore_game(&root.join("Nexus").join(folder), None, &mut data) {
                Ok(true) => {
                    if let Some(game) = data.games.last() {
                        if !Path::new(game.game["directory"].as_str().unwrap_or("")).is_dir() {
                            report.warnings.push(format!("Jogo recuperado; monte o disco no caminho original ou associe o jogo novamente: {}", game.game["name"]));
                        }
                    }
                    if let Err(e) = nexus_local::save(&data) { data.games.truncate(before); report.warnings.push(e); break; }
                    report.restored += 1;
                },
                Ok(false) => report.skipped += 1,
                Err(e) => report.warnings.push(e),
            }
        }
        Ok(report)
    }).await.map_err(error)?
}
#[cfg(test)]
mod tests {
    use super::*;
    fn base() -> PathBuf {
        let p =
            std::env::temp_dir().join(format!("peligames-backup-test-{}", uuid::Uuid::new_v4()));
        fs::create_dir(&p).unwrap();
        p
    }
    #[test]
    fn uninstall_preserved_recovery_survives_source_removal_and_restores() {
        let base=base();let (game,storage)=fixture(&base);
        let source=base.join("original-recovery");
        write_snapshot_from(&game,&storage,&source,false,None).unwrap();
        let preserved=base.join("preserved");fs::create_dir(&preserved).unwrap();
        let copy=preserve_recovery_at(&source,&preserved).unwrap();
        fs::remove_dir_all(&source).unwrap();fs::remove_dir_all(&storage).unwrap();
        assert_eq!(fs::read(copy.join("data/archives/mod.zip")).unwrap(),b"package");
        assert!(restore_game_at(&copy,Some(&base.join("new-game")),&mut Workspace::default(),Some(&base.join("new-storage"))).unwrap());
        fs::remove_dir_all(base).unwrap();
    }
    #[test]
    fn delete_all_recoveries_keeps_installed_mods_and_exported_zips() {
        let base=base();let root=base.join("game");
        fs::create_dir_all(root.join(".peligames/mod-recovery/data")).unwrap();
        fs::create_dir_all(root.join(".peligames/mods")).unwrap();
        fs::write(root.join(".peligames/mods/package.zip"),b"installed").unwrap();
        fs::write(root.join("game.exe"),b"game").unwrap();
        let exported=base.join("exported.zip");fs::write(&exported,b"backup").unwrap();
        let preserved=base.join("preserved");fs::create_dir(&preserved).unwrap();
        fs::write(preserved.join("copy"),b"internal").unwrap();
        delete_recovery_copies(&[root.clone()].into_iter().collect(),&preserved).unwrap();
        assert!(!root.join(".peligames/mod-recovery").exists());assert!(!preserved.exists());
        assert!(root.join(".peligames/mods/package.zip").is_file());assert!(root.join("game.exe").is_file());assert!(exported.is_file());
        fs::remove_dir_all(base).unwrap();
    }
    #[test]
    fn eligibility_requires_an_installed_nexus_mod() {
        let root = base(); let (mut game, _) = fixture(&root);
        assert!(has_installed_mods(&game)); // Disabled but installed is still recoverable.
        game.mods[0].installed = false;
        assert!(!has_installed_mods(&game));
        game.mods.clear(); assert!(!has_installed_mods(&game));
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn zip_roundtrip_restores_validated_nexus_snapshot() {
        let root = base(); let (game, storage) = fixture(&root);
        let source = root.join("source"); fs::create_dir_all(source.join("Nexus")).unwrap();
        let folder = format!("example-game--{}", game.id);
        write_snapshot_from(&game, &storage, &source.join("Nexus").join(&folder), false, None).unwrap();
        json(&source.join("backup.json"), &Backup { format: 2, games: vec![folder.clone()] }).unwrap();
        let zip = root.join("backup.zip"); compress_backup(&source, &zip).unwrap();
        assert!(compress_backup(&source, &zip).is_err()); // Never overwrite a backup.
        let dest = root.join("extracted"); fs::create_dir(&dest).unwrap();
        extract_backup(&zip, &dest).unwrap();
        let mut workspace = Workspace::default();
        assert!(restore_game_at(&dest.join("Nexus").join(folder), Some(&root.join("relocated-game")), &mut workspace, Some(&root.join("restored"))).unwrap());
        assert_eq!(fs::read(&workspace.games[0].mods[0].archive).unwrap(), b"package");
        assert!(workspace.games[0].mods[0].installed);
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn zip_rejects_traversal_duplicates_and_symlinks() {
        use std::io::Write;
        let root = base();
        for (index, names) in [vec!["../escaped"], vec!["/escaped"], vec!["Nexus/../../escaped"], vec!["Nexus/a", "Nexus/a"]].into_iter().enumerate() {
            let path = root.join(format!("bad-{index}.zip"));
            let mut archive = zip::ZipWriter::new(fs::File::create(&path).unwrap());
            for name in names { archive.start_file(name, zip::write::FileOptions::default()).unwrap(); archive.write_all(b"unsafe").unwrap(); }
            archive.finish().unwrap(); let dest = root.join(format!("out-{index}")); fs::create_dir(&dest).unwrap();
            assert!(extract_backup(&path, &dest).is_err());
        }
        let path = root.join("symlink.zip"); let mut archive = zip::ZipWriter::new(fs::File::create(&path).unwrap());
        archive.add_symlink("Nexus/link", "../../escaped", zip::write::FileOptions::default()).unwrap(); archive.finish().unwrap();
        let dest = root.join("out-link"); fs::create_dir(&dest).unwrap(); assert!(extract_backup(&path, &dest).is_err());
        assert!(!root.join("escaped").exists()); fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn deletion_preserves_game_and_neighboring_preferences() {
        let root = base();
        let hidden = root.join(".peligames");
        fs::create_dir_all(hidden.join("mod-recovery/archives")).unwrap();
        fs::write(hidden.join("mod-recovery/archives/mod.zip"), b"mod").unwrap();
        fs::write(hidden.join("dlssnr.json"), b"preferences").unwrap();
        fs::write(root.join("game.exe"), b"game").unwrap();
        delete_game_copy(&root).unwrap();
        assert!(!hidden.join("mod-recovery").exists());
        assert_eq!(fs::read(hidden.join("dlssnr.json")).unwrap(), b"preferences");
        assert!(root.join("game.exe").exists());
        fs::remove_file(hidden.join("dlssnr.json")).unwrap();
        delete_game_copy(&root).unwrap();
        assert!(!hidden.exists());
        delete_game_copy(&root).unwrap();
        fs::remove_dir_all(root).unwrap();
    }
    #[cfg(unix)]
    #[test]
    fn deletion_rejects_linked_backup_directories() {
        use std::os::unix::fs::symlink;
        let root = base(); let outside = base();
        fs::write(outside.join("keep"), b"safe").unwrap();
        symlink(&outside, root.join(".peligames")).unwrap();
        assert!(delete_game_copy(&root).is_err());
        fs::remove_file(root.join(".peligames")).unwrap();
        fs::create_dir(root.join(".peligames")).unwrap();
        symlink(&outside, root.join(".peligames/mod-recovery")).unwrap();
        assert!(delete_game_copy(&root).is_err());
        assert_eq!(fs::read(outside.join("keep")).unwrap(), b"safe");
        fs::remove_dir_all(root).unwrap(); fs::remove_dir_all(outside).unwrap();
    }
    #[test]
    fn individual_choices_override_global_without_affecting_other_games() {
        let mut s = BackupSettings::default();
        assert!(!game_enabled(&s, "a"));
        s.game_overrides.insert("a".into(), true);
        assert!(game_enabled(&s, "a"));
        assert!(!game_enabled(&s, "b"));
        assert!(any_enabled(&s));
        s.per_game = true;
        s.game_overrides.insert("a".into(), false);
        assert!(!game_enabled(&s, "a"));
        assert!(game_enabled(&s, "b"));
        s.per_game = false;
        assert!(!any_enabled(&s));
    }
    #[test]
    fn old_settings_default_to_global_and_overrides_survive_serialization() {
        let mut s: BackupSettings = serde_json::from_str(r#"{"per_game":true}"#).unwrap();
        assert!(game_enabled(&s, "a"));
        s.game_overrides.insert("a".into(), false);
        let s: BackupSettings = serde_json::from_slice(&serde_json::to_vec(&s).unwrap()).unwrap();
        assert!(!game_enabled(&s, "a"));
        assert!(game_enabled(&s, "b"));
    }
    #[test]
    fn rejects_escape_and_absolute_paths() {
        for p in ["../x", "/etc/passwd", "a/../b", "a\\b", ""] {
            assert!(relative(p).is_err());
        }
        assert!(relative("archives/file.zip").is_ok());
    }
    #[test]
    fn validates_content_and_detects_corruption() {
        let p = base();
        fs::write(p.join("a"), "mod").unwrap();
        let files = BTreeMap::from([("a".into(), hash(&p.join("a")).unwrap())]);
        validate_files(&p, &files, true).unwrap();
        fs::write(p.join("a"), "changed").unwrap();
        assert!(validate_files(&p, &files, true).is_err());
        validate_files(&p, &files, false).unwrap();
        fs::remove_dir_all(p).unwrap();
    }
    #[test]
    fn copy_does_not_walk_symlinks() {
        let p = base();
        let source = p.join("source");
        fs::create_dir(&source).unwrap();
        std::os::unix::fs::symlink("/etc", source.join("external")).unwrap();
        assert!(copy_tree(&source, &p.join("target"), false, None).is_err());
        fs::remove_dir_all(p).unwrap();
    }
    #[test]
    fn rebase_uses_path_boundaries() {
        let mut v = serde_json::json!({"path":"/old/home/profiles/file","other":"/old/home-evil/file","text":"Name /old/home"});
        rebase(&mut v, Path::new("/old/home"), Path::new("/new/home"));
        assert_eq!(v["path"], "/new/home/profiles/file");
        assert_eq!(v["other"], "/old/home-evil/file");
        assert_eq!(v["text"], "Name /old/home");
    }
    fn fixture(base: &Path) -> (NexusGame, PathBuf) {
        let storage = base.join("old-store");
        fs::create_dir(&storage).unwrap();
        let id = uuid::Uuid::new_v4().to_string();
        let mid = uuid::Uuid::new_v4().to_string();
        let profile = uuid::Uuid::new_v4().to_string();
        fs::create_dir(storage.join("archives")).unwrap();
        fs::write(storage.join("archives/mod.zip"), b"package").unwrap();
        fs::create_dir_all(storage.join("profiles").join(&profile)).unwrap();
        fs::write(
            storage.join("profiles").join(&profile).join("init.lua"),
            b"script",
        )
        .unwrap();
        fs::write(storage.join("deployment.json"),serde_json::to_vec(&serde_json::json!({"method":"copy","sources":{"init.lua":storage.join("profiles").join(&profile).join("init.lua")},"targets":{"init.lua":base.join("old-game/init.lua")},"files":{}})).unwrap()).unwrap();
        let game=serde_json::from_value(serde_json::json!({"id":id,"game":{"name":"Example","directory":base.join("old-game")},"platform":"proton","mods":[{"id":mid,"name":"Readable mod","version":"1.2","archive":storage.join("archives/mod.zip"),"size":7,"installed":true,"enabled":false}],"profile":profile})).unwrap();
        (game, storage)
    }
    #[test]
    fn repairs_owned_links_and_preserves_regular_files_and_external_links() {
        let base = base();
        let (mut game, old_storage) = fixture(&base);
        let root = base.join("new-game");
        fs::create_dir_all(root.join("bin/x64")).unwrap();
        fs::write(root.join("bin/x64/Cyberpunk2077.exe"), b"MZfixture").unwrap();
        game.game["directory"] = root.to_string_lossy().into_owned().into();
        let new_storage = base.join("new-store");
        fs::create_dir(&new_storage).unwrap();
        let revision = game.profile.as_deref().unwrap();
        let profile = PathBuf::from("profiles").join(revision);
        fs::create_dir_all(new_storage.join(&profile)).unwrap();
        let names = [
            "archive/pc/mod/a.archive",
            "archive/pc/mod/b.archive",
            "archive/pc/mod/c.archive",
            "archive/pc/mod/d.archive",
        ];
        let mut sources = serde_json::Map::new();
        let mut targets = serde_json::Map::new();
        fs::create_dir_all(root.join("archive/pc/mod")).unwrap();
        for (i, name) in names.iter().enumerate() {
            let old = old_storage.join(&profile).join(format!("{i}.archive"));
            let new = new_storage.join(&profile).join(format!("{i}.archive"));
            fs::write(&new, b"archive").unwrap();
            sources.insert(name.to_string(), old.to_string_lossy().into_owned().into());
            targets.insert(
                name.to_string(),
                root.join(name).to_string_lossy().into_owned().into(),
            );
            match i {
                0 => std::os::unix::fs::symlink(&old, root.join(name)).unwrap(),
                1 => fs::write(root.join(name), b"user file").unwrap(),
                2 => std::os::unix::fs::symlink(base.join("unrelated"), root.join(name)).unwrap(),
                _ => {
                    fs::write(&old, b"archive").unwrap();
                    std::os::unix::fs::symlink(&old, root.join(name)).unwrap();
                }
            }
        }
        json(
            &new_storage.join("deployment.json"),
            &serde_json::json!({"method":"symlink","sources":sources,"targets":targets}),
        )
        .unwrap();
        repair_links(
            &game,
            &new_storage,
            &old_storage,
            &new_storage,
            &root,
            &root,
        )
        .unwrap();
        assert_eq!(
            fs::read_link(root.join(names[0])).unwrap(),
            new_storage.join(&profile).join("0.archive")
        );
        assert_eq!(fs::read(root.join(names[1])).unwrap(), b"user file");
        assert_eq!(
            fs::read_link(root.join(names[2])).unwrap(),
            base.join("unrelated")
        );
        assert_eq!(
            fs::read_link(root.join(names[3])).unwrap(),
            new_storage.join(&profile).join("3.archive")
        );
        fs::remove_dir_all(base).unwrap();
    }
    #[test]
    fn roundtrip_keeps_packages_states_and_rebases_records() {
        let base = base();
        let (game, storage) = fixture(&base);
        let backup = base.join("snapshot");
        write_snapshot_from(&game, &storage, &backup, false, None).unwrap();
        let target = base.join("new-store");
        let new_game = base.join("new-game");
        let mut workspace = Workspace::default();
        assert!(restore_game_at(&backup, Some(&new_game), &mut workspace, Some(&target)).unwrap());
        let restored = &workspace.games[0];
        assert_eq!(restored.mods[0].name, "Readable mod");
        assert_eq!(restored.mods[0].version, "1.2");
        assert!(restored.mods[0].installed);
        assert!(!restored.mods[0].enabled);
        assert_eq!(fs::read(&restored.mods[0].archive).unwrap(), b"package");
        assert_eq!(
            restored.game["directory"],
            new_game.to_string_lossy().as_ref()
        );
        let manifest: serde_json::Value =
            serde_json::from_slice(&fs::read(target.join("deployment.json")).unwrap()).unwrap();
        assert!(manifest["sources"]["init.lua"]
            .as_str()
            .unwrap()
            .starts_with(target.to_str().unwrap()));
        assert_eq!(
            manifest["targets"]["init.lua"],
            new_game.join("init.lua").to_string_lossy().as_ref()
        );
        assert!(!restore_game_at(
            &backup,
            Some(&new_game),
            &mut workspace,
            Some(&base.join("other"))
        )
        .unwrap());
        assert!(!base.join("other").exists());
        fs::remove_dir_all(base).unwrap();
    }
    #[test]
    fn unchanged_storage_is_skipped_and_reused_without_reading() {
        let base = base();
        let (game, storage) = fixture(&base);
        let target = base.join("recovery");
        write_snapshot_from(&game, &storage, &target, false, None).unwrap();
        let first = previous_snapshot(&target).unwrap();
        assert!(unchanged(&game, &storage, &first, false).unwrap());
        assert!(!unchanged(&game, &storage, &first, true).unwrap(), "outro modo de cópia");
        let mut renamed = game.clone();
        renamed.mods[0].name = "Other".into();
        assert!(!unchanged(&renamed, &storage, &first, false).unwrap(), "registro do jogo mudou");
        // A package unchanged on disk is taken from the previous copy, not read again:
        // the previous copy's (same size) content shows up in the new one.
        fs::write(target.join("data/archives/mod.zip"), b"PACKAGE").unwrap();
        fs::write(storage.join("deployment.json"), b"{}").unwrap();
        assert!(!unchanged(&game, &storage, &first, false).unwrap(), "arquivo mudou");
        write_snapshot_from(&game, &storage, &target, false, Some(&first)).unwrap();
        assert_eq!(fs::read(target.join("data/archives/mod.zip")).unwrap(), b"PACKAGE");
        assert_eq!(fs::read(target.join("data/deployment.json")).unwrap(), b"{}");
        let second = previous_snapshot(&target).unwrap();
        assert!(unchanged(&game, &storage, &second, false).unwrap());
        fs::remove_dir_all(base).unwrap();
    }
    #[test]
    fn copies_leave_out_rebuildable_folders() {
        let base = base();
        let (game, storage) = fixture(&base);
        for folder in ["archive-cache", "downloads", "logs"] {
            fs::create_dir_all(storage.join(folder)).unwrap();
            fs::write(storage.join(folder).join("file.zip"), b"x").unwrap();
        }
        let full = base.join("full");
        write_snapshot_from(&game, &storage, &full, false, None).unwrap();
        let files = previous_snapshot(&full).unwrap().files;
        assert!(files.keys().any(|name| name.starts_with("profiles")));
        assert!(!files.keys().any(|name| ["archive-cache", "downloads", "logs"].iter().any(|folder| name.starts_with(folder))));
        let lean = base.join("lean");
        write_snapshot_from(&game, &storage, &lean, true, None).unwrap();
        let snapshot = read_snapshot(&lean).unwrap();
        assert!(snapshot.lean && !snapshot.files.keys().any(|name| name.starts_with("profiles")));
        assert!(snapshot.files.contains_key("archives/mod.zip"));
        fs::remove_dir_all(base).unwrap();
    }
    #[test]
    fn corrupt_snapshot_does_not_create_destination() {
        let base = base();
        let (game, storage) = fixture(&base);
        let backup = base.join("snapshot");
        write_snapshot_from(&game, &storage, &backup, false, None).unwrap();
        fs::write(backup.join("data/archives/mod.zip"), "bad").unwrap();
        let target = base.join("new-store");
        assert!(restore_game_at(&backup, None, &mut Workspace::default(), Some(&target)).is_err());
        assert!(!target.exists());
        fs::remove_dir_all(base).unwrap();
    }
}

/// Explicitly selected disk/library root, for games not registered in a fresh Steam/home.
pub async fn recover_mods_from_disk(directory: String) -> Result<Report, String> {
    crate::tauri::async_runtime::spawn_blocking(move || {
        let _op=OPERATIONS.lock().map_err(error)?;
        let _lock=nexus_local::STORAGE.lock().map_err(error)?;
        let root=fs::canonicalize(directory).map_err(error)?;existing_directory(&root)?;
        let mut data=nexus_local::load()?;let mut report=Report::default();let mut count=0;
        for entry in walkdir::WalkDir::new(&root).max_depth(10).follow_links(false).into_iter().filter_entry(|entry| {
            entry.file_type().is_dir() && (entry.depth()==0 || !matches!(entry.file_name().to_str(),Some(".peligames"|"node_modules"|"pfx"|"compatdata"|".git")))
        }) {
            let entry=match entry{Ok(e)=>e,Err(e)=>{report.warnings.push(e.to_string());continue}};
            count+=1;if count>50_000{report.warnings.push("Limite de varredura atingido; selecione uma pasta de biblioteca mais específica.".into());break;}
            let hidden=entry.path().join(".peligames");if !hidden.exists(){continue;}
            if hidden.join("mod-recovery").exists(){match recover(entry.path(),&mut data){Ok(true)=>{nexus_local::save(&data)?;report.restored+=1;},Ok(false)=>report.skipped+=1,Err(e)=>report.warnings.push(e)}}

        }
        Ok(report)
    }).await.map_err(error)?
}

/// Called with the operation/storage locks held by complete uninstall.
pub(super) fn forget_uninstalled(ids:&std::collections::BTreeSet<String>)->Result<(),String>{
    if ids.is_empty(){return Ok(());}
    let mut s=settings()?;
    for id in ids{s.game_errors.remove(id);s.game_overrides.insert(id.clone(),false);}
    json(&settings_path()?,&s)?;
    if let Ok(mut pending)=PENDING.lock(){if let Some(games)=pending.as_mut(){games.retain(|game|!ids.contains(&game.id));}}
    Ok(())
}
