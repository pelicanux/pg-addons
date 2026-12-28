//! Mod profiles (create/rename/delete/switch/options) and Bethesda savegames management.

pub async fn user_profiles(game_id: &str) -> Result<serde_json::Value, String> {
    let list =
        super::super::nexus_user_profiles::nexus_user_profiles(game_id.to_string()).await?;
    serde_json::to_value(list).map_err(|e| e.to_string())
}

pub async fn create_user_profile(game_id: &str, name: &str, copy: bool) -> Result<(), String> {
    super::super::nexus_user_profiles::create_nexus_user_profile(
        game_id.to_string(),
        name.to_string(),
        copy,
    )
    .await?;
    Ok(())
}

pub async fn rename_user_profile(game_id: &str, id: &str, name: &str) -> Result<(), String> {
    super::super::nexus_user_profiles::rename_nexus_user_profile(
        game_id.to_string(),
        id.to_string(),
        name.to_string(),
    )
    .await?;
    Ok(())
}

pub async fn delete_user_profile(game_id: &str, id: &str) -> Result<(), String> {
    super::super::nexus_user_profiles::delete_nexus_user_profile(
        game_id.to_string(),
        id.to_string(),
    )
    .await?;
    Ok(())
}

pub async fn set_profile_options(
    game_id: &str,
    id: &str,
    own_saves: bool,
    own_settings: bool,
) -> Result<(), String> {
    super::super::nexus_user_profiles::set_nexus_profile_options(
        game_id.to_string(),
        id.to_string(),
        own_saves,
        own_settings,
    )
    .await?;
    Ok(())
}

pub async fn switch_user_profile(game_id: &str, id: &str) -> Result<(), String> {
    super::super::nexus_user_profiles::switch_nexus_user_profile(
        game_id.to_string(),
        id.to_string(),
    )
    .await?;
    Ok(())
}

pub async fn saves(game_id: &str) -> Result<serde_json::Value, String> {
    let s = super::super::nexus_saves::nexus_saves(game_id.to_string()).await?;
    serde_json::to_value(s).map_err(|e| e.to_string())
}

pub async fn other_saves(
    game_id: &str,
    from: Option<String>,
) -> Result<serde_json::Value, String> {
    let list = super::super::nexus_saves::nexus_other_saves(game_id.to_string(), from).await?;
    serde_json::to_value(list).map_err(|e| e.to_string())
}

pub async fn save_screenshot(game_id: &str, file: &str) -> Result<String, String> {
    super::super::nexus_saves::nexus_save_screenshot(game_id.to_string(), file.to_string()).await
}

pub async fn delete_saves(game_id: &str, files: Vec<String>) -> Result<(), String> {
    super::super::nexus_saves::delete_nexus_saves(game_id.to_string(), files).await?;
    Ok(())
}

pub async fn transfer_saves(
    game_id: &str,
    from: Option<String>,
    files: Vec<String>,
    keep: bool,
) -> Result<(), String> {
    super::super::nexus_saves::transfer_nexus_saves(game_id.to_string(), from, files, keep).await?;
    Ok(())
}

pub async fn restore_save_plugins(game_id: &str, file: &str) -> Result<(), String> {
    super::super::nexus_saves::restore_nexus_save_plugins(game_id.to_string(), file.to_string())
        .await?;
    Ok(())
}
