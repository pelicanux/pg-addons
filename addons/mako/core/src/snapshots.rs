//! Ownership of the profiles written for each game. A change that needs a new launch leaves the
//! previous profile behind, because a launcher may still hold a command that names it. Turning
//! MAKO off ends that: every profile of the game stops asking for it and frees its runtime.
use crate::{profile_key, write};
use std::{
    fs,
    path::{Path, PathBuf},
};

const OWNER: &str = "game";

/// Records which game a profile belongs to.
pub(crate) fn claim(script: &Path, key: &str) -> Result<(), String> {
    write(
        &script.with_extension(OWNER),
        profile_key(key).as_bytes(),
        0o600,
    )
}

/// Profiles from before `claim` are recognized by the identity they were named after.
fn owned(path: &Path, bytes: &[u8], key: &str) -> bool {
    let recorded = |extension| fs::read_to_string(path.with_extension(extension)).ok();
    match recorded(OWNER) {
        Some(owner) => owner == profile_key(key),
        None => std::str::from_utf8(bytes).is_ok_and(|settings| {
            recorded("identity")
                .is_some_and(|name| name == profile_key(&format!("{key}:{settings}")))
        }),
    }
}

pub(crate) fn retire(profiles: &Path, key: &str, previous: Option<&Path>) -> Result<(), String> {
    let previous = previous.map(|script| script.with_extension("json"));
    let found: Vec<PathBuf> = fs::read_dir(profiles)
        .map_err(|e| e.to_string())?
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_file()))
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension == "json")
        })
        .collect();
    for path in found {
        let Ok(bytes) = fs::read(&path) else { continue };
        let Ok(mut settings) = serde_json::from_slice::<serde_json::Value>(&bytes) else {
            continue;
        };
        if settings["enabled"] != true
            || !(previous.as_ref() == Some(&path) || owned(&path, &bytes, key))
        {
            continue;
        }
        settings["enabled"] = false.into();
        write(
            &path,
            &serde_json::to_vec(&settings).map_err(|e| e.to_string())?,
            0o600,
        )?;
    }
    Ok(())
}
