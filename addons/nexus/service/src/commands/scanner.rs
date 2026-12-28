use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
};

fn canonical_or_self(path: &Path) -> PathBuf {
    fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

fn unique_libraries(candidates: Vec<PathBuf>) -> Vec<PathBuf> {
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for path in candidates {
        if seen.insert(canonical_or_self(&path)) {
            out.push(path);
        }
    }
    out
}

pub fn parse_acf_file(path: &Path) -> Option<(String, String, String)> {
    let content = fs::read_to_string(path).ok()?;
    let (mut appid, mut name, mut installdir) = (String::new(), String::new(), String::new());
    for line in content.lines() {
        let l = line.trim();
        if l.starts_with("\"appid\"") {
            appid = l.replace("\"appid\"", "").replace('"', "").trim().to_string();
        } else if l.starts_with("\"name\"") {
            name = l.replace("\"name\"", "").replace('"', "").trim().to_string();
        } else if l.starts_with("\"installdir\"") {
            installdir = l
                .replace("\"installdir\"", "")
                .replace('"', "")
                .trim()
                .to_string();
        }
    }
    if !appid.is_empty() && !name.is_empty() && !installdir.is_empty() {
        Some((appid, name, installdir))
    } else {
        None
    }
}

fn parse_library_folders(path: &Path) -> Vec<PathBuf> {
    let mut folders = Vec::new();
    if let Ok(content) = fs::read_to_string(path) {
        for line in content.lines() {
            let l = line.trim();
            if l.starts_with("\"path\"") {
                let p = l
                    .replace("\"path\"", "")
                    .replace('"', "")
                    .trim()
                    .replace("\\\\", "/");
                let folder_path = PathBuf::from(p);
                if folder_path.exists() {
                    folders.push(folder_path);
                }
            }
        }
    }
    folders
}

pub fn steam_libraries(home: &Path) -> Vec<PathBuf> {
    let steam_paths = vec![
        home.join(".local/share/Steam"),
        home.join(".steam/steam"),
        home.join(".var/app/com.valvesoftware.Steam/.local/share/Steam"),
        home.join(".var/app/com.valvesoftware.Steam/data/Steam"),
    ];
    let mut libraries = Vec::new();
    for steam_path in steam_paths {
        let vdf_path = steam_path.join("config/libraryfolders.vdf");
        if vdf_path.exists() {
            libraries.extend(parse_library_folders(&vdf_path));
            libraries.push(steam_path);
        }
    }
    unique_libraries(libraries)
}

pub(super) fn nexus_store_games(_home: &Path) -> Vec<serde_json::Value> {
    Vec::new()
}
