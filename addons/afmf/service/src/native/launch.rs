//! What the launcher saves for each game, and what this integration reads from it.
use super::{error, RpcError, Value};
use peligames_addon_kit::native_ui::{Launch, Selection};
use peligames_afmf::Settings;
use peligames_mangohud_layers as mangohud;

/// Settings saved for the game, read as the launch entrypoint does.
pub(super) fn settings(launch: Option<&Launch>) -> Settings {
    launch
        .and_then(|launch| launch.selection.as_ref())
        .map(|selection| Settings {
            enabled: selection.enabled,
            ..Settings::from_saved(&selection.data)
        })
        .unwrap_or_default()
}

/// Asks the launcher to save the settings; the launch entrypoint receives the same data.
pub(super) fn select(settings: &Settings) -> Result<Value, RpcError> {
    let selection = Selection {
        enabled: settings.enabled,
        data: serde_json::to_value(settings).map_err(|e| error(e.to_string()))?,
    };
    Ok(serde_json::json!({"launch": {"selection": selection}}))
}

/// The launch entrypoint refuses to start a monitored game without this layer.
pub(super) fn monitoring_ready() -> bool {
    let (file, name, arch) = mangohud::LAYERS[0];
    mangohud::host_directories()
        .iter()
        .any(|directory| mangohud::manifest(&directory.join(file), name, arch).is_some())
}
