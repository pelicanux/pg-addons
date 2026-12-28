//! Catalog, mod details, dependency queue, and Nexus Collections API wrappers.
use crate::tauri;

pub fn available_domains() -> Vec<(String, String)> {
    let mut domains: Vec<_> = super::super::nexus_modules::registry()
        .definitions
        .iter()
        .filter(|d| !d.domain.is_empty())
        .map(|d| (d.domain.clone(), d.name.clone()))
        .collect();
    domains.sort_by(|a, b| a.1.cmp(&b.1));
    domains.dedup_by(|a, b| a.0 == b.0);
    domains
}

pub async fn catalog_games() -> Result<serde_json::Value, String> {
    let games = super::super::nexus_catalog::list_nexus_catalog_games().await?;
    serde_json::to_value(games).map_err(|e| e.to_string())
}

pub async fn catalog_page(
    domain: &str,
    feed: &str,
    offset: u32,
    count: Option<u32>,
    search: Option<String>,
) -> Result<serde_json::Value, String> {
    let res = super::super::nexus_catalog::list_nexus_catalog_page(
        domain.to_string(),
        feed.to_string(),
        offset,
        Some(count.unwrap_or(20)),
        search,
    )
    .await?;
    serde_json::to_value(res).map_err(|e| e.to_string())
}

pub async fn catalog_mods(domain: &str, feed: &str) -> Result<serde_json::Value, String> {
    let res =
        super::super::nexus_catalog::list_nexus_catalog_mods(domain.to_string(), feed.to_string())
            .await?;
    serde_json::to_value(res).map_err(|e| e.to_string())
}

pub async fn catalog_mod_details(
    domain: &str,
    mod_id: u64,
    file_id: Option<u64>,
) -> Result<serde_json::Value, String> {
    let res = super::super::nexus_catalog::get_nexus_catalog_mod(
        domain.to_string(),
        mod_id,
        file_id,
    )
    .await?;
    serde_json::to_value(res).map_err(|e| e.to_string())
}

pub async fn load_collection(
    game_id: &str,
    reference: &str,
) -> Result<super::super::nexus_collections::CollectionPlan, String> {
    super::super::nexus_collections::load_nexus_collection(
        game_id.to_string(),
        reference.to_string(),
    )
    .await
}

pub async fn install_collection(
    game_id: &str,
    reference: &str,
    optional: Vec<u64>,
) -> Result<serde_json::Value, String> {
    let res = super::super::nexus_collections::install_nexus_collection(
        tauri::app_handle(),
        game_id.to_string(),
        reference.to_string(),
        optional,
    )
    .await?;
    serde_json::to_value(res).map_err(|e| e.to_string())
}

pub async fn download_catalog_file(
    game_id: &str,
    domain: &str,
    mod_id: u64,
    file_id: u64,
) -> Result<Option<String>, String> {
    super::super::nexus_downloads::request_nexus_dependency(
        tauri::app_handle(),
        game_id.to_string(),
        domain.to_string(),
        mod_id,
        file_id,
    )
    .await
}

pub async fn queue_downloads(
    game_id: &str,
    files: Vec<(String, u64, u64)>,
) -> Result<(), String> {
    let entries = files
        .into_iter()
        .map(|(domain, mod_id, file_id)| super::super::nexus_downloads::QueueFile {
            domain,
            mod_id,
            file_id,
        })
        .collect();
    super::super::nexus_downloads::queue_nexus_downloads(
        tauri::app_handle(),
        game_id.to_string(),
        entries,
    )
    .await
}
