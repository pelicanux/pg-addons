//! Plugins, LOOT sorting/rules/groups, generic BG3 load order, archives, and game checks/tools.

pub async fn plugins(game_id: &str) -> Result<serde_json::Value, String> {
    let view = super::super::nexus_plugins::nexus_plugins(game_id.to_string()).await?;
    serde_json::to_value(view).map_err(|e| e.to_string())
}

pub async fn set_plugin_enabled(game_id: &str, name: &str, enabled: bool) -> Result<(), String> {
    super::super::nexus_plugins::set_nexus_plugin_enabled(
        game_id.to_string(),
        name.to_string(),
        enabled,
    )
    .await?;
    Ok(())
}

pub async fn set_plugin_order(game_id: &str, order: Vec<String>) -> Result<(), String> {
    super::super::nexus_plugins::set_nexus_plugin_order(game_id.to_string(), order).await?;
    Ok(())
}

pub async fn set_plugin_autosort(game_id: &str, enabled: bool) -> Result<(), String> {
    super::super::nexus_plugins::set_nexus_plugin_autosort(game_id.to_string(), enabled).await?;
    Ok(())
}

pub async fn sort_plugins(game_id: &str) -> Result<(), String> {
    super::super::nexus_plugins::sort_nexus_plugins(game_id.to_string()).await?;
    Ok(())
}

pub async fn set_plugin_rule(
    game_id: &str,
    plugin: &str,
    kind: &str,
    target: &str,
    add: bool,
) -> Result<(), String> {
    super::super::nexus_plugins::set_nexus_plugin_rule(
        game_id.to_string(),
        plugin.to_string(),
        kind.to_string(),
        target.to_string(),
        add,
    )
    .await?;
    Ok(())
}

pub async fn set_plugin_group(
    game_id: &str,
    plugin: &str,
    group: Option<String>,
) -> Result<(), String> {
    super::super::nexus_plugins::set_nexus_plugin_group(
        game_id.to_string(),
        plugin.to_string(),
        group,
    )
    .await?;
    Ok(())
}

pub async fn add_plugin_group(
    game_id: &str,
    name: &str,
    after: Vec<String>,
) -> Result<(), String> {
    super::super::nexus_plugins::add_nexus_plugin_group(
        game_id.to_string(),
        name.to_string(),
        after,
    )
    .await?;
    Ok(())
}

pub async fn set_plugin_ghost(game_id: &str, name: &str, ghost: bool) -> Result<(), String> {
    super::super::nexus_plugins::set_nexus_plugin_ghost(
        game_id.to_string(),
        name.to_string(),
        ghost,
    )
    .await?;
    Ok(())
}

pub async fn set_plugin_light(
    game_id: &str,
    name: &str,
    light: Option<bool>,
) -> Result<(), String> {
    super::super::nexus_plugins::set_nexus_plugin_light(
        game_id.to_string(),
        name.to_string(),
        light,
    )
    .await?;
    Ok(())
}

pub async fn loot_status(game_id: &str) -> Result<serde_json::Value, String> {
    let st = super::super::nexus_loot::nexus_loot_status(game_id.to_string()).await?;
    serde_json::to_value(st).map_err(|e| e.to_string())
}

pub async fn update_loot(game_id: &str) -> Result<(), String> {
    super::super::nexus_loot::update_nexus_loot_masterlist(game_id.to_string()).await?;
    Ok(())
}

pub async fn archive_order(game_id: &str) -> Result<serde_json::Value, String> {
    let view = super::super::nexus_archive_order::nexus_archive_order(game_id.to_string()).await?;
    serde_json::to_value(view).map_err(|e| e.to_string())
}

pub async fn set_archive_order(game_id: &str, order: Vec<String>) -> Result<(), String> {
    super::super::nexus_archive_order::set_nexus_archive_order(game_id.to_string(), order).await?;
    Ok(())
}

pub async fn load_order(game_id: &str) -> Result<serde_json::Value, String> {
    let view = super::super::nexus_load_order::nexus_load_order(game_id.to_string()).await?;
    serde_json::to_value(view).map_err(|e| e.to_string())
}

pub async fn set_load_order(game_id: &str, order: Vec<String>) -> Result<(), String> {
    super::super::nexus_load_order::set_nexus_load_order(game_id.to_string(), order).await?;
    Ok(())
}

pub async fn set_load_order_auto_export(game_id: &str, enabled: bool) -> Result<(), String> {
    super::super::nexus_load_order::set_nexus_load_order_auto_export(game_id.to_string(), enabled)
        .await?;
    Ok(())
}

pub async fn import_load_order(game_id: &str, source: &str) -> Result<(), String> {
    super::super::nexus_load_order::import_nexus_load_order(
        game_id.to_string(),
        source.to_string(),
    )
    .await?;
    Ok(())
}

pub async fn export_load_order(game_id: &str, target: &str) -> Result<(), String> {
    super::super::nexus_load_order::export_nexus_load_order(
        game_id.to_string(),
        target.to_string(),
    )
    .await?;
    Ok(())
}

pub async fn game_checks(game_id: &str) -> Result<serde_json::Value, String> {
    let checks = super::super::nexus_gamebryo::nexus_game_checks(game_id.to_string()).await?;
    serde_json::to_value(checks).map_err(|e| e.to_string())
}

pub async fn set_game_file_aside(game_id: &str, path: &str, aside: bool) -> Result<(), String> {
    super::super::nexus_gamebryo::set_nexus_game_file_aside(
        game_id.to_string(),
        path.to_string(),
        aside,
    )
    .await?;
    Ok(())
}

pub async fn download_loader(game_id: &str, name: Option<String>) -> Result<(), String> {
    super::super::nexus_gamebryo::download_nexus_loader(game_id.to_string(), name).await?;
    Ok(())
}

pub async fn ignore_extender_errors(game_id: &str) -> Result<(), String> {
    super::super::nexus_gamebryo::ignore_nexus_extender_errors(game_id.to_string()).await?;
    Ok(())
}

pub async fn set_bsa_redirection(game_id: &str, enabled: bool) -> Result<(), String> {
    super::super::nexus_gamebryo::set_nexus_bsa_redirection(game_id.to_string(), enabled).await?;
    Ok(())
}

pub async fn open_game_tool(game_id: &str, name: &str) -> Result<(), String> {
    super::super::nexus_local::open_nexus_game_tool(game_id.to_string(), name.to_string()).await
}
