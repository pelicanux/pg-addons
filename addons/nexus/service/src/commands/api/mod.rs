//! Unified typed modular facade over Nexus backend commands for the GPUI UI.
mod catalog;
mod load_order;
mod mod_label;
mod mods;
mod profiles_saves;
mod system;

pub use catalog::*;
pub use load_order::*;
pub use mods::*;
pub use profiles_saves::*;
pub use system::*;

use crate::account_oauth;
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Clone, Serialize, Deserialize)]
pub struct WorkspaceView {
    pub games: Vec<GameView>,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct GameView {
    pub id: String,
    pub name: String,
    pub directory: String,
    pub platform: String,
    pub compat_data: String,
    pub proton: String,
    pub nexus_domain: String,
    pub adapter: String,
    pub running: bool,
    pub deploy_method: super::nexus_deploy_methods::Method,
    pub profile: Option<String>,
    pub launch_options: Option<String>,
    pub mods_dir: Option<String>,
    pub load_order_kind: String,
    pub saves_supported: bool,
    pub game_tools: Vec<String>,
    pub mods: Vec<ModView>,
    pub detected_mods: Vec<DetectedView>,
    pub frameworks: Vec<FrameworkView>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ModView {
    pub id: String,
    pub name: String,
    pub version: String,
    /// The site or the package may still supply the name or version.
    pub incomplete_label: bool,
    pub identification_note: Option<String>,
    pub archive: String,
    pub size: u64,
    pub installed: bool,
    pub enabled: bool,
    pub replace_originals: bool,
    pub has_fomod: bool,
    pub manual_root: Option<super::nexus_local::ManualRoot>,
    pub domain: Option<String>,
    pub mod_id: Option<u64>,
    pub file_id: Option<u64>,
    pub requirements: super::nexus_catalog::Requirements,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DetectedView {
    pub name: String,
    pub enabled: bool,
    pub mod_id: Option<u64>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FrameworkView {
    pub name: String,
    pub mod_id: u64,
    pub url: String,
    pub installed: bool,
    pub kind: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AccountState {
    pub account: Option<account_oauth::NexusAccount>,
    pub pending: bool,
    pub temporary: bool,
    pub in_use: bool,
    pub keyring_error: Option<String>,
}

fn game_to_view(g: &super::nexus_local::NexusGame) -> GameView {
    let dir = g.game["directory"].as_str().unwrap_or_default().to_string();
    let def = super::nexus_deployment::definition(g);
    let frameworks = def
        .as_ref()
        .map(|m| {
            super::nexus_deployment::framework_status(m, Path::new(&dir))
                .into_iter()
                .map(|f| FrameworkView {
                    name: f.name,
                    mod_id: f.mod_id,
                    url: f.url,
                    installed: f.installed,
                    kind: f.kind,
                })
                .collect()
        })
        .unwrap_or_default();
    let load_order_kind = def
        .as_ref()
        .and_then(|d| d.activation.as_ref())
        .and_then(|a| serde_json::to_value(a.kind).ok())
        .and_then(|v| v.as_str().map(str::to_string))
        .unwrap_or_default();
    let saves_supported = def.as_ref().is_some_and(|d| d.saves.is_some());
    let game_tools = def
        .as_ref()
        .map(|d| d.tools.iter().map(|t| t.name.clone()).collect())
        .unwrap_or_default();
    let mods_dir = super::nexus_storage::directory(g)
        .ok()
        .map(|p| p.join("archives"))
        .map(|p| p.to_string_lossy().into_owned());
    GameView {
        id: g.id.clone(),
        name: g.game["name"].as_str().unwrap_or("Jogo").to_string(),
        directory: dir,
        platform: g.platform.clone(),
        compat_data: g.compat_data.clone(),
        proton: g.proton.clone(),
        nexus_domain: g.nexus_domain.clone(),
        adapter: g.adapter.clone(),
        running: g.running,
        deploy_method: g.deploy_method.clone(),
        profile: g.profile.clone(),
        launch_options: g.launch_options.clone(),
        mods_dir,
        load_order_kind,
        saves_supported,
        game_tools,
        mods: g
            .mods
            .iter()
            .map(|m| (m, mod_label::label(m)))
            .map(|(m, (name, version))| ModView {
                id: m.id.clone(),
                name,
                version,
                incomplete_label: mod_label::incomplete(m),
                identification_note: m.identification_note.clone(),
                archive: m.archive.clone(),
                size: m.size,
                installed: m.installed,
                enabled: m.enabled,
                replace_originals: m.replace_originals,
                has_fomod: m.fomod_selection.is_some() || m.fomod_files.is_some(),
                manual_root: m.manual_root.clone(),
                domain: m.nexus_source.as_ref().map(|s| s.domain.clone()),
                mod_id: m.nexus_source.as_ref().map(|s| s.mod_id),
                file_id: m.nexus_source.as_ref().map(|s| s.file_id),
                requirements: m
                    .nexus_source
                    .as_ref()
                    .map(|s| s.requirements.clone())
                    .unwrap_or(super::nexus_catalog::Requirements {
                        items: Vec::new(),
                        complete: true,
                        error: None,
                    }),
            })
            .collect(),
        detected_mods: g
            .detected_mods
            .iter()
            .map(|d| DetectedView {
                name: d.name.clone(),
                enabled: d.enabled,
                mod_id: d.mod_id,
            })
            .collect(),
        frameworks,
    }
}

pub use super::nexus_local::ContextSupport;

pub async fn inspect_context_support(
    ctx: &peligames_addon_kit::native_ui::Context,
) -> Result<Option<ContextSupport>, String> {
    let ctx = ctx.clone();
    tokio::task::spawn_blocking(move || super::nexus_local::inspect_context_support(&ctx))
        .await
        .map_err(|e| e.to_string())?
}

pub async fn ensure_game(
    ctx: &peligames_addon_kit::native_ui::Context,
) -> Result<Option<String>, String> {
    let ctx = ctx.clone();
    tokio::task::spawn_blocking(move || super::nexus_local::ensure_context_game(&ctx))
        .await
        .map_err(|e| e.to_string())?
}

pub async fn get_game(game_id: &str) -> Result<Option<GameView>, String> {
    let ws = super::nexus_local::load_nexus_workspace().await?;
    Ok(ws
        .games
        .iter()
        .find(|g| g.id == game_id)
        .map(game_to_view))
}

pub async fn workspace() -> Result<WorkspaceView, String> {
    let ws = super::nexus_local::load_nexus_workspace().await?;
    Ok(WorkspaceView {
        games: ws.games.iter().map(game_to_view).collect(),
    })
}

pub async fn scan_library() -> Result<(), String> {
    super::nexus_local::scan_nexus_library(crate::tauri::app_handle()).await?;
    Ok(())
}

pub async fn inspect_game(source: &str) -> Result<serde_json::Value, String> {
    let report = super::nexus_local::inspect_nexus_game(source.to_string()).await?;
    serde_json::to_value(report).map_err(|e| e.to_string())
}

pub async fn list_modules() -> Result<serde_json::Value, String> {
    let registry = super::nexus_modules::list_nexus_modules().await?;
    serde_json::to_value(registry).map_err(|e| e.to_string())
}
