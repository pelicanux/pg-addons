//! Bounded archive and standalone mod reading into an owned cache, never into game paths.
use super::{
    nexus_local::{LocalMod, NexusGame},
    nexus_profile::directory,
};
use std::{fs, io::Read, path::Path};
use super::nexus_space::MAX_ENTRIES;
pub(super) use peligames_archive::{safe_name, FILE_LIMIT, TOTAL_LIMIT};
/// Converts a 7z/rar package to ZIP, bounded by the free space at `destination`.
pub(super) fn normalize(source: &Path, destination: &Path) -> Result<(), String> {
    let space = super::nexus_space::available(destination)?;
    peligames_archive::normalize_within(source, destination, peligames_archive::Limits { entries: MAX_ENTRIES, file: space, total: space })
}
pub(super) const FORMATS: &[&str] = &[
    "zip",
    "7z",
    "rar",
    "fbmod",
    "fbpack",
    "daimod",
    "package",
    "ts4script",
    "dll",
    "pak",
    "mem",
    "dl_bin",
    "stream",
    "gpu_resources",
];
pub(super) fn supported_filename(name: &str) -> bool {
    !name.contains(['/', '\\'])
        && (FORMATS.contains(
            &Path::new(name)
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_ascii_lowercase()
                .as_str(),
        ) || super::nexus_patches::parts(name).is_some())
}
fn single(source: &Path, destination: &Path, name: &str) -> Result<(), String> {
    let name = safe_name(name)?;
    if name.contains('/') || name.len() > 240 {
        return Err("Nome de arquivo de mod inválido.".into());
    }
    let file = fs::File::open(source).map_err(|e| e.to_string())?;
    let metadata = file.metadata().map_err(|e| e.to_string())?;
    if !metadata.is_file() {
        return Err("Arquivo de mod inválido.".into());
    }
    super::nexus_space::ensure(destination, metadata.len())?;
    let mut zip = zip::ZipWriter::new(fs::File::create(destination).map_err(|e| e.to_string())?);
    zip.start_file(name, zip::write::FileOptions::default().large_file(metadata.len() > u64::from(u32::MAX)))
        .map_err(|e| e.to_string())?;
    let copied =
        std::io::copy(&mut file.take(metadata.len() + 1), &mut zip).map_err(|e| e.to_string())?;
    if copied != metadata.len() {
        return Err("Arquivo de mod foi alterado durante a leitura.".into());
    }
    zip.finish()
        .map_err(|e| e.to_string())?
        .sync_all()
        .map_err(|e| e.to_string())
}
/// Reserves `archives/<mod>-<version>.<ext>` (`-2`, `-3`… for repeats) by creating
/// it empty, so concurrent imports never share a file. The mod id stays in the
/// workspace entry, never in the name.
pub(super) fn reserve_package(folder: &Path, name: &str, version: &str, extension: &str) -> Result<std::path::PathBuf, String> {
    if extension.is_empty() || !extension.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
        return Err("Extensão de pacote inválida.".into());
    }
    let label = if version.trim().is_empty() { name.to_string() } else { format!("{name} {version}") };
    let stem = crate::core::paths::names::slug(&label);
    for number in 1..=16384 {
        let path = folder.join(if number == 1 { format!("{stem}.{extension}") } else { format!("{stem}-{number}.{extension}") });
        match fs::OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(_) => return Ok(path),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error.to_string()),
        }
    }
    Err("Não foi possível reservar um nome para o pacote.".into())
}
/// The mod's stored package: the file recorded in `item.archive` inside the
/// game's `archives`, or `<id>.<ext>` saved before readable names.
pub(super) fn stored_package(game: &NexusGame, item: &LocalMod) -> Result<std::path::PathBuf, String> {
    uuid::Uuid::parse_str(&item.id).map_err(|_| "Mod inválido.")?;
    let folder = directory(game)?.join("archives");
    let recorded = Path::new(&item.archive).file_name().and_then(|name| name.to_str())
        .filter(|name| !name.starts_with('.') && super::nexus_modules::relative(name))
        .map(|name| folder.join(name));
    let extension = Path::new(&item.archive).extension().and_then(|ext| ext.to_str()).unwrap_or("").to_ascii_lowercase();
    let legacy = folder.join(format!("{}.{extension}", item.id));
    Ok(match recorded {
        Some(path) if path.is_file() || !legacy.is_file() => path,
        _ => legacy,
    })
}
/// Converted copies of a package (`archive-cache/<package>.zip`, `<package>-smapi.zip`),
/// including the `<id>-<hash>.zip` names used before readable names.
pub(super) fn remove_cached(game: &NexusGame, item: &LocalMod) {
    let Ok(cache) = directory(game).map(|d| d.join("archive-cache")) else { return };
    if let Some(stem) = stored_package(game, item).ok().and_then(|p| p.file_stem().and_then(|s| s.to_str()).map(String::from)) {
        for name in [format!("{stem}.zip"), format!("{stem}-smapi.zip")] { let _ = fs::remove_file(cache.join(name)); }
    }
    if let Ok(entries) = fs::read_dir(&cache) {
        for entry in entries.flatten() {
            if entry.file_name().to_str().is_some_and(|name| name.starts_with(&format!("{}-", item.id)) && name.ends_with(".zip")) { let _ = fs::remove_file(entry.path()); }
        }
    }
}
/// A cached conversion is current when written after its package (packages are
/// never rewritten in place: a new import gets a new file).
pub(super) fn cache_current(cache: &Path, package: &Path) -> bool {
    let modified = |path: &Path| fs::metadata(path).and_then(|m| m.modified()).ok();
    cache.is_file() && matches!((modified(cache), modified(package)), (Some(cache), Some(package)) if cache >= package)
}
/// Gives a package saved as `<id>.<ext>` its readable name and records it.
pub(super) fn readable_package(game: &NexusGame, item: &mut LocalMod) -> Result<bool, String> {
    let recorded = Path::new(&item.archive);
    if recorded.file_stem().and_then(|s| s.to_str()) != Some(item.id.as_str()) && recorded.is_file() {
        return Ok(false);
    }
    let current = stored_package(game, item)?;
    if current.file_stem().and_then(|s| s.to_str()) != Some(item.id.as_str()) || !current.is_file() {
        let recorded = current.to_string_lossy().into_owned();
        let changed = current.is_file() && item.archive != recorded;
        if changed { item.archive = recorded; }
        return Ok(changed);
    }
    let extension = current.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    let target = reserve_package(current.parent().ok_or("Pasta de pacotes inválida.")?, &item.name, &item.version, &extension)?;
    if let Err(error) = fs::rename(&current, &target) {
        let _ = fs::remove_file(&target);
        return Err(error.to_string());
    }
    remove_cached(game, &LocalMod { archive: current.to_string_lossy().into_owned(), ..item.clone() });
    item.archive = target.to_string_lossy().into_owned();
    Ok(true)
}
pub(super) fn open(game: &NexusGame, item: &LocalMod) -> Result<zip::ZipArchive<fs::File>, String> {
    uuid::Uuid::parse_str(&item.id).map_err(|_| "Mod inválido.")?;
    let extension = Path::new(&item.archive)
        .extension()
        .and_then(|ext| ext.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let original = if item
        .name
        .to_ascii_lowercase()
        .ends_with(&format!(".{extension}"))
    {
        item.name.clone()
    } else {
        format!("{}.{extension}", item.name)
    };
    let archive = ["zip", "7z", "rar"].contains(&extension.as_str());
    if !archive && !supported_filename(&original) {
        return Err("Formato de arquivo não suportado.".into());
    }
    let source = stored_package(game, item)?;
    let path = if extension == "zip" {
        source
    } else {
        let cache = directory(game)?.join("archive-cache");
        fs::create_dir_all(&cache).map_err(|e| e.to_string())?;
        let stem = source.file_stem().and_then(|s| s.to_str()).ok_or("Nome de pacote inválido.")?;
        let target = cache.join(format!("{stem}.zip"));
        // A loose file is stored under the mod's current name; a rename rebuilds it.
        let current = cache_current(&target, &source) && (archive || fs::File::open(&target).ok()
            .and_then(|f| zip::ZipArchive::new(f).ok())
            .is_some_and(|mut zip| zip.len() == 1 && zip.by_index(0).is_ok_and(|entry| entry.name() == original)));
        if !current {
            let temporary = cache.join(format!(".{stem}-{}.tmp", uuid::Uuid::new_v4()));
            let result = if ["7z", "rar"].contains(&extension.as_str()) {
                normalize(&source, &temporary)
            } else {
                single(&source, &temporary, &original)
            };
            let result =
                result.and_then(|_| fs::rename(&temporary, &target).map_err(|e| e.to_string()));
            if let Err(error) = result {
                let _ = fs::remove_file(&temporary);
                return Err(error);
            }
        }
        target
    };
    let mut zip = zip::ZipArchive::new(fs::File::open(path).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    if zip.len() > MAX_ENTRIES {
        return Err("Entradas demais no pacote.".into());
    }
    let mut seen = std::collections::BTreeSet::new();
    for index in 0..zip.len() {
        let entry = zip.by_index(index).map_err(|e| e.to_string())?;
        let name = safe_name(entry.name())?;
        if entry
            .unix_mode()
            .is_some_and(|mode| mode & 0o170000 == 0o120000)
        {
            return Err("Links não são aceitos no pacote.".into());
        }
        if entry.is_dir() {
            continue;
        }
        if !seen.insert(name.to_ascii_lowercase()) {
            return Err(format!("Arquivo duplicado no pacote: {name}"));
        }
    }
    super::nexus_smapi::prepare(game, item, zip)
}
/// Bytes `zip` takes once extracted.
pub(super) fn extracted_size(zip: &mut zip::ZipArchive<fs::File>) -> Result<u64, String> {
    (0..zip.len()).try_fold(0u64, |total, index| {
        total.checked_add(zip.by_index(index).map_err(|e| e.to_string())?.size()).ok_or_else(|| "Pacote grande demais.".to_string())
    })
}
/// The destinations chosen for each package file.
pub(super) fn targets_by_source(files: Vec<(String, String)>) -> std::collections::HashMap<String, Vec<String>> {
    let mut targets = std::collections::HashMap::<String, Vec<String>>::new();
    for (source, target) in files { targets.entry(source).or_default().push(target); }
    targets
}
