//! Mod archive library, installation plan, FOMOD/manual root, deployment & per-game settings.

/// Extensions offered when choosing a mod file.
pub fn archive_formats() -> Vec<String> {
    super::super::nexus_archive::FORMATS.iter().map(|format| format.to_string()).collect()
}

pub fn supported_archive_file(name: &str) -> bool {
    super::super::nexus_archive::supported_filename(name.trim())
}

pub async fn import_archive(game_id: &str, path: &str) -> Result<(), String> {
    super::super::nexus_local::import_nexus_archive(game_id.to_string(), path.to_string())
        .await?;
    Ok(())
}

pub async fn install_mod(
    game_id: &str,
    mod_id: &str,
    selection: Option<Vec<String>>,
) -> Result<(), String> {
    super::super::nexus_local::install_nexus_mod(
        game_id.to_string(),
        mod_id.to_string(),
        selection,
    )
    .await?;
    Ok(())
}

pub async fn set_mod_enabled(game_id: &str, mod_id: &str, enabled: bool) -> Result<(), String> {
    super::super::nexus_local::set_nexus_mod_enabled(
        game_id.to_string(),
        mod_id.to_string(),
        enabled,
    )
    .await?;
    Ok(())
}

pub async fn move_mod(game_id: &str, mod_id: &str, up: bool) -> Result<(), String> {
    super::super::nexus_local::move_nexus_mod(game_id.to_string(), mod_id.to_string(), up).await?;
    Ok(())
}

pub async fn remove_mod(game_id: &str, mod_id: &str) -> Result<(), String> {
    super::super::nexus_local::remove_nexus_archive(game_id.to_string(), mod_id.to_string())
        .await?;
    Ok(())
}

pub async fn refresh_mod_labels(game_id: &str) -> Result<(), String> {
    super::super::nexus_local::refresh_nexus_mod_labels(game_id.to_string()).await?;
    Ok(())
}

pub async fn mod_overrides(game_id: &str) -> Result<Vec<(String, String, Vec<String>)>, String> {
    let items = super::super::nexus_local::nexus_mod_overrides(game_id.to_string()).await?;
    Ok(items
        .into_iter()
        .filter_map(|o| {
            let v = serde_json::to_value(o).ok()?;
            let overridden = v["overridden"]
                .as_array()
                .map(|arr| {
                    arr.iter()
                        .filter_map(|s| s.as_str().map(str::to_string))
                        .collect()
                })
                .unwrap_or_default();
            Some((
                v["target"].as_str()?.to_string(),
                v["winner"].as_str().unwrap_or_default().to_string(),
                overridden,
            ))
        })
        .collect())
}

pub async fn plan_mod(
    game_id: &str,
    mod_id: &str,
    selection: Option<Vec<String>>,
) -> Result<super::super::nexus_deployment::InstallationPlan, String> {
    super::super::nexus_local::plan_nexus_installation(
        game_id.to_string(),
        mod_id.to_string(),
        selection,
    )
    .await
}

pub async fn package_layout(game_id: &str, mod_id: &str) -> Result<serde_json::Value, String> {
    let layout = super::super::nexus_local::nexus_package_layout(
        game_id.to_string(),
        mod_id.to_string(),
    )
    .await?;
    serde_json::to_value(layout).map_err(|e| e.to_string())
}

pub async fn set_manual_root(
    game_id: &str,
    mod_id: &str,
    source: String,
    destination: String,
) -> Result<(), String> {
    let root = if source.is_empty() && destination.is_empty() {
        None
    } else {
        Some(super::super::nexus_local::ManualRoot {
            source,
            destination,
        })
    };
    super::super::nexus_local::set_nexus_manual_root(
        game_id.to_string(),
        mod_id.to_string(),
        root,
    )
    .await?;
    Ok(())
}

pub async fn set_replace_originals(
    game_id: &str,
    mod_id: &str,
    enabled: bool,
) -> Result<(), String> {
    super::super::nexus_local::set_nexus_mod_replace_originals(
        game_id.to_string(),
        mod_id.to_string(),
        enabled,
    )
    .await
}

pub async fn set_domain(game_id: &str, domain: &str) -> Result<(), String> {
    super::super::nexus_local::configure_nexus_domain(game_id.to_string(), domain.to_string())
        .await?;
    Ok(())
}

pub async fn deploy_options(
    game_id: &str,
) -> Result<Vec<(super::super::nexus_deploy_methods::Method, bool, String)>, String> {
    let opts = super::super::nexus_local::nexus_deploy_options(game_id.to_string()).await?;
    Ok(opts
        .into_iter()
        .filter_map(|o| {
            let v = serde_json::to_value(o).ok()?;
            let method: super::super::nexus_deploy_methods::Method =
                serde_json::from_value(v["method"].clone()).ok()?;
            Some((
                method,
                v["available"].as_bool().unwrap_or(false),
                v["reason"].as_str().unwrap_or_default().to_string(),
            ))
        })
        .collect())
}

pub async fn set_deploy_method(
    game_id: &str,
    method: super::super::nexus_deploy_methods::Method,
) -> Result<(), String> {
    super::super::nexus_local::configure_nexus_deploy(game_id.to_string(), method).await?;
    Ok(())
}

pub async fn configure_settings(
    game_id: &str,
    directory: &str,
    compat_data: &str,
    proton: &str,
) -> Result<(), String> {
    super::super::nexus_local::configure_nexus_settings(
        game_id.to_string(),
        directory.to_string(),
        compat_data.to_string(),
        proton.to_string(),
    )
    .await?;
    Ok(())
}

pub async fn reset_game(game_id: &str) -> Result<(), String> {
    let id = game_id.to_string();
    tokio::task::spawn_blocking(move || super::super::nexus_local::reset_game_mods(&id))
        .await
        .map_err(|e| e.to_string())?
}
