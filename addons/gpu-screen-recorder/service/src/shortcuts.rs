//! In-game shortcut preferences, checked against the other shortcuts of the game.
use peligames_gpu_screen_recorder::{
    capture::{key, shortcuts::Preferences},
    paths,
};
use serde_json::Value;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Refusal {
    Unsupported,
    Repeated,
    Search,
    Overlay,
    MangoHud,
    Unreadable,
}

impl Refusal {
    fn message(self) -> &'static str {
        match self {
            Self::Unsupported => "This key cannot be used in a shortcut",
            Self::Repeated => "Choose a different shortcut for each capture action",
            Self::Search => "This shortcut opens the library search",
            Self::Overlay => "This shortcut opens the PeliGames overlay",
            Self::MangoHud => "This shortcut belongs to MangoHUD",
            Self::Unreadable => "Cannot read shortcut preferences",
        }
    }
}
impl From<Refusal> for String {
    fn from(refusal: Refusal) -> Self {
        refusal.message().into()
    }
}

pub(crate) fn check(preferences: &Preferences) -> Result<(), Refusal> {
    let mut keys = Vec::new();
    for (_, value) in preferences.bindings() {
        let key = key::parse(value).map_err(|_| Refusal::Unsupported)?;
        if keys.contains(&key) {
            return Err(Refusal::Repeated);
        }
        keys.push(key);
    }
    // The shared contract owns the reserved combinations; only that rule is left here.
    preferences.validate().map_err(|_| Refusal::Search)?;
    let overlay = read("frame-overlay.json")?;
    if preferences
        .conflict(overlay["shortcut"].as_str().unwrap_or("F8"))
        .is_some()
    {
        return Err(Refusal::Overlay);
    }
    let monitoring = read("MangoHUD/profile.json")?;
    let taken = monitoring["settings"].as_object().is_some_and(|settings| {
        settings.iter().any(|(name, value)| {
            (name.starts_with("toggle_") || name == "reset_fps_metrics")
                && value
                    .as_str()
                    .is_some_and(|value| preferences.conflict(value).is_some())
        })
    });
    if taken {
        return Err(Refusal::MangoHud);
    }
    Ok(())
}

pub(crate) fn save(preferences: &Preferences) -> Result<(), String> {
    peligames_mod_config::write_atomic_bytes(
        &paths::app_path("capture-shortcuts.json")?,
        &serde_json::to_vec(preferences).map_err(|e| e.to_string())?,
        0o600,
    )
}

fn read(name: &str) -> Result<Value, Refusal> {
    let path = paths::app_path(name).map_err(|_| Refusal::Unreadable)?;
    match std::fs::read(path) {
        Ok(bytes) if bytes.len() <= 1024 * 1024 => {
            serde_json::from_slice(&bytes).map_err(|_| Refusal::Unreadable)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Value::Null),
        _ => Err(Refusal::Unreadable),
    }
}
