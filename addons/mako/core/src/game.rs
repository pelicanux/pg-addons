use crate::{files, profiles, versions, Failure, Settings};
use std::path::Path;
pub struct State {
    pub settings: Settings,
    pub installed: bool,
    pub versions: Vec<versions::Installed>,
}
pub fn inspect(storage: &Path, key: &str, profile: Option<&Path>) -> Result<State, String> {
    files::check_directory(storage)?;
    let settings = match profile {
        Some(path) => profiles::read(storage, path)?,
        None => match profiles::selected(storage, key) {
            // Reset stays within reach, and the next save replaces the unreadable file.
            Err(error) if error == Failure::Profile.code() => Settings::default(),
            saved => saved?.unwrap_or_default(),
        },
    };
    let mut settings: Settings = settings;
    if settings.backend != "mako" {
        settings = Settings::default();
    }
    if settings.runtime_version.is_empty() {
        settings.runtime_version = versions::current(storage, "mako")?;
    }
    let directory = versions::location(storage, "mako", &settings.runtime_version)?;
    Ok(State {
        installed: crate::validate_runtime_at(&directory, "mako").is_ok(),
        settings,
        versions: versions::installed(storage, "mako")?,
    })
}
