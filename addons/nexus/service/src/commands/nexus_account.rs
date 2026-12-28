//! Catalog requests use the same account lock and OAuth session as native hosts.
use serde_json;
use std::time::Duration;
pub use crate::account_oauth::{
    NexusAccount, before_request, clear_legacy_key, credential_for, observe_response, with_account,
};
#[cfg(test)]
use crate::account_oauth::{ACCOUNT_LOCK, credential_result};
pub async fn load_nexus_account() -> Result<Option<NexusAccount>, String> {
    crate::account_oauth::load_nexus_account().await
}
pub async fn disconnect_nexus_account() -> Result<(), String> {
    crate::account_oauth::disconnect_nexus_account().await
}
// Internal only: callers select fixed metadata endpoints and return typed summaries.
/// OAuth-authenticated GraphQL request; GraphQL errors are refused.
pub(super) async fn graphql(body: serde_json::Value) -> Result<serde_json::Value, String> {
    let data = request_metadata("https://api.nexusmods.com/v2/graphql", Some(body)).await?;
    if data.get("errors").is_some_and(|value| value.as_array().is_none_or(|errors| !errors.is_empty())) {
        return Err("O Nexus recusou a consulta.".into());
    }
    Ok(data)
}
/// Authenticated GET on an api.nexusmods.com URL.
pub(super) async fn api(url: &str) -> Result<serde_json::Value, String> {
    if !url.starts_with("https://api.nexusmods.com/") { return Err("Endereço Nexus inválido.".into()); }
    request_metadata(url, None).await
}
pub(super) async fn metadata(path: &str) -> Result<serde_json::Value, String> {
    request_metadata(&format!("https://api.nexusmods.com/v1/{path}"), None).await
}
pub(super) async fn catalog_page(domain: &str, offset: u32, count: u32, most_downloaded: bool, search: &str) -> Result<serde_json::Value, String> {
    let sort = if most_downloaded {
        serde_json::json!([{ "downloads": { "direction": "DESC" } }])
    } else {
        // A deterministic default order makes pagination stable; no category filter.
        serde_json::json!([{ "createdAt": { "direction": "DESC" } }])
    };
    let body = catalog_request(domain, offset, count, sort, search);
    let data = request_metadata("https://api.nexusmods.com/v2/graphql", Some(body)).await?;
    if data.get("errors").is_some_and(|value| value.as_array().is_none_or(|errors| !errors.is_empty())) {
        return Err("Não foi possível consultar o catálogo completo Nexus.".into());
    }
    data.pointer("/data/mods").filter(|value| value.is_object()).cloned()
        .ok_or_else(|| "Catálogo Nexus indisponível.".into())
}
/// `supportsVortex` of each mod: the Nexus page offers the mod manager download.
pub(super) async fn vortex_support(domain: &str, ids: &[u64]) -> Result<std::collections::HashMap<u64, bool>, String> {
    let mut support = std::collections::HashMap::new();
    for chunk in ids.chunks(100) {
        let keys: Vec<_> = chunk.iter().map(|id| serde_json::json!({"gameDomain": domain, "modId": id})).collect();
        let data = graphql(serde_json::json!({"query": "query PeliGamesVortex($ids: [CompositeDomainWithIdInput!]!) { legacyModsByDomain(ids: $ids) { nodes { modId supportsVortex } } }", "variables": serde_json::json!({"ids": keys})})).await?;
        for node in data.pointer("/data/legacyModsByDomain/nodes").and_then(|v| v.as_array()).ok_or("Resposta Nexus inválida.")? {
            if let (Some(id), Some(flag)) = (node["modId"].as_u64(), node["supportsVortex"].as_bool()) { support.insert(id, flag); }
        }
    }
    Ok(support)
}
/// `supportsVortex` of one mod. The per-file `manager` flag is not used: current
/// main files of SMAPI, Jotunn and CET report 0 although the site offers the
/// mod manager download for them.
pub(super) async fn supports_vortex(domain: &str, mod_id: u64) -> Result<bool, String> {
    vortex_support(domain, &[mod_id]).await?.get(&mod_id).copied().ok_or_else(|| "Mod não encontrado no Nexus.".into())
}
fn catalog_request(domain: &str, offset: u32, count: u32, sort: serde_json::Value, search: &str) -> serde_json::Value {
    // Only mods installable by a mod manager (the Nexus "Vortex" button).
    let mut filter = serde_json::json!({"op":"AND", "gameDomainName":[{"value":domain,"op":"EQUALS"}], "supportsVortex":[{"value":true,"op":"EQUALS"}]});
    if !search.is_empty() {
        filter["nameStemmed"] = serde_json::json!([{"value":search,"op":"MATCHES"}]);
    }
    serde_json::json!({
        "query": "query PeliGamesCatalog($filter: ModsFilter!, $offset: Int!, $count: Int!, $sort: [ModsSort!]) { mods(filter: $filter, sort: $sort, count: $count, offset: $offset) { totalCount nodes { mod_id: modId name summary picture_url: pictureUrl author version downloads } } }",
        "variables": {"filter":filter,"offset":offset,"count":count,"sort":sort}
    })
}
#[cfg(test)]
mod catalog_search_tests {
    use super::*;
    #[test]
    fn search_preserves_game_scope_and_server_pagination() {
        let body = catalog_request("cyberpunk2077", 40, 20, serde_json::json!([]), "Cyber Engine");
        let vars = &body["variables"];
        assert_eq!(vars["filter"]["op"], "AND");
        assert_eq!(vars["filter"]["gameDomainName"][0]["value"], "cyberpunk2077");
        assert_eq!(vars["filter"]["nameStemmed"][0]["value"], "Cyber Engine");
        assert_eq!(vars["filter"]["nameStemmed"][0]["op"], "MATCHES");
        assert_eq!(vars["filter"]["supportsVortex"][0]["value"], true, "só mods com download por gerenciador");
        assert_eq!(vars["offset"], 40); assert_eq!(vars["count"], 20);
        let body = catalog_request("palworld", 0, 30, serde_json::json!([]), "");
        assert!(body["variables"]["filter"].get("nameStemmed").is_none());
    }
}
pub(super) async fn mod_requirements(
    game_id: u64,
    mod_id: u64,
) -> Result<serde_json::Value, String> {
    let body = serde_json::json!({
        "query": "query modRequirements($modId: ID!, $gameId: ID!) { mod(modId: $modId, gameId: $gameId) { legacyModRequirementsEnabled modRequirements { nexusRequirements(count: 100) { nodes { externalRequirement gameId id modId modName notes url } totalCount } dlcRequirements { gameExpansion { name } notes } } } }",
        "variables": { "modId": mod_id.to_string(), "gameId": game_id.to_string() }
    });
    let data = request_metadata("https://api.nexusmods.com/v2/graphql", Some(body)).await?;
    if data
        .get("errors")
        .is_some_and(|v| v.as_array().is_none_or(|a| !a.is_empty()))
    {
        return Err("Não foi possível consultar os requisitos Nexus.".into());
    }
    data.pointer("/data/mod")
        .filter(|v| v.is_object())
        .cloned()
        .ok_or_else(|| "Requisitos Nexus indisponíveis.".into())
}
// Fixed official endpoints only; never send tokens to external metadata URLs.
pub(super) async fn file_requirements(game_domain: &str, file_id: u64) -> Result<serde_json::Value, String> {
    super::nexus_catalog::domain(game_domain)?;
    if file_id == 0 { return Err("Arquivo Nexus inválido.".into()); }
    let version = request_metadata(&format!("https://api.nexusmods.com/v3/games/{game_domain}/mod-file-versions/{file_id}"), None).await?;
    let id = version.pointer("/data/id").and_then(|v| v.as_str())
        .filter(|v| !v.is_empty() && v.bytes().all(|b| b.is_ascii_digit()))
        .ok_or("Identificação da versão Nexus indisponível.")?;
    request_metadata(&format!("https://api.nexusmods.com/v3/mod-file-versions/{id}/dependencies"), None).await
}
async fn request_metadata(
    url: &str,
    body: Option<serde_json::Value>,
) -> Result<serde_json::Value, String> {
    let url = url.to_owned();
    with_account(async move { request_metadata_locked(&url, body).await }).await
}
async fn request_metadata_locked(
    url: &str,
    body: Option<serde_json::Value>,
) -> Result<serde_json::Value, String> {
    let token = crate::oauth::access(false).await?
        .ok_or("Conecte sua conta na aba Conexão dentro de Gerenciar.")?;
    let mut header = reqwest::header::HeaderValue::from_str(&format!("Bearer {token}"))
        .map_err(|_| "Credencial Nexus inválida.")?;
    header.set_sensitive(true);
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(25))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|_| "Falha ao iniciar a consulta Nexus.")?;
    let request = || {
        let request = if let Some(body) = body.as_ref() { client.post(url).json(body) } else { client.get(url) };
        request.header(reqwest::header::USER_AGENT, concat!("PeliGames/", env!("CARGO_PKG_VERSION")))
            .header("Application-Name", "PeliGames")
            .header("Application-Version", env!("CARGO_PKG_VERSION"))
    };
    before_request().await?;
    let mut response = request().header(reqwest::header::AUTHORIZATION, header).send().await
        .map_err(|_| "Não foi possível consultar o Nexus Mods. Verifique sua conexão.")?;
    // Retry authentication once only; never turn rate-limit responses into loops.
    if response.status().as_u16() == 401 {
        observe_response(&response);
        let token = crate::oauth::access(true).await?.ok_or("Reconecte sua conta Nexus.")?;
        before_request().await?;
        response = request().bearer_auth(token).send().await
            .map_err(|_| "Não foi possível consultar o Nexus Mods. Verifique sua conexão.")?;
    }
    observe_response(&response);
    match response.status().as_u16() {
        200 => {}
        401 | 403 => return Err("Acesso recusado. Verifique a conexão na aba Conta Nexus.".into()),
        404 => return Err("Jogo, mod ou arquivo não encontrado no Nexus.".into()),
        429 => {
            return Err(
                "Limite de consultas Nexus atingido. Aguarde antes de tentar novamente.".into(),
            )
        }
        _ => return Err("O Nexus Mods está indisponível. Tente novamente mais tarde.".into()),
    }
    let mut body = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|_| "Falha ao receber os dados do Nexus.")?
    {
        if body.len() + chunk.len() > 16 * 1024 * 1024 {
            return Err("Resposta Nexus excedeu o limite.".into());
        }
        body.extend_from_slice(&chunk);
    }
    serde_json::from_slice(&body).map_err(|_| "Resposta Nexus inválida.".into())
}

#[cfg(test)]
mod auth_regression_tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    #[test]
    fn missing_keyring_items_can_be_cleared_repeatedly() {
        for action in ["lookup", "clear", "clear"] {
            assert_eq!(credential_result(action, Some(1), String::new(), &[]).unwrap(), None);
        }
        assert_eq!(credential_result("clear", Some(0), String::new(), &[]).unwrap(), None);
        assert_eq!(credential_result("lookup", Some(0), "test-credential\n".into(), &[]).unwrap(), Some("test-credential".into()));
    }

    #[test]
    fn keyring_failures_are_not_mistaken_for_missing_items() {
        for (action, code, output, diagnostic) in [
            ("clear", Some(1), "", "keyring is locked: private-token"),
            ("lookup", Some(1), "unexpected output", ""),
            ("store", Some(1), "", ""),
            ("clear", Some(2), "", ""),
            ("clear", None, "", ""),
        ] {
            let error = credential_result(action, code, output.into(), diagnostic.as_bytes()).unwrap_err();
            assert!(!error.contains("private-token"));
        }
    }

    #[test]
    fn cancelled_request_finishes_rotation_before_logout() {
        tokio::runtime::Runtime::new().unwrap().block_on(async {
            // Exercise cancellation both before the refresh result arrives and
            // while a blocking keyring write is underway. No real keyring is used.
            for during_write in [false, true] {
                let credentials = Arc::new(Mutex::new(Some("old-refresh".to_string())));
                let write_credentials = credentials.clone();
                let (started_tx, started_rx) = tokio::sync::oneshot::channel();
                let (release_tx, release_rx) = std::sync::mpsc::channel();
                let requester = tokio::spawn(with_account(async move {
                    if during_write {
                        tokio::task::spawn_blocking(move || {
                            let _ = started_tx.send(());
                            release_rx.recv().map_err(|_| "test cancelled".to_string())?;
                            *write_credentials.lock().unwrap() = Some("rotated-refresh".into());
                            Ok::<_, String>(())
                        }).await.map_err(|_| "test writer failed".to_string())??;
                    } else {
                        let _ = started_tx.send(());
                        tokio::task::spawn_blocking(move || release_rx.recv())
                            .await.map_err(|_| "test wait failed".to_string())?
                            .map_err(|_| "test cancelled".to_string())?;
                        *write_credentials.lock().unwrap() = Some("rotated-refresh".into());
                    }
                    Ok(())
                }));
                tokio::time::timeout(Duration::from_secs(5), started_rx).await.unwrap().unwrap();
                requester.abort();
                assert!(requester.await.unwrap_err().is_cancelled());
                assert!(ACCOUNT_LOCK.try_lock().is_err(), "cancellation released the account lock before persistence");

                let logout_credentials = credentials.clone();
                let logout = tokio::spawn(with_account(async move {
                    // Logout must see the committed rotation, then erase it.
                    assert_eq!(logout_credentials.lock().unwrap().as_deref(), Some("rotated-refresh"));
                    *logout_credentials.lock().unwrap() = None;
                    Ok(())
                }));
                release_tx.send(()).unwrap();
                tokio::time::timeout(Duration::from_secs(5), logout).await.unwrap().unwrap().unwrap();
                assert!(credentials.lock().unwrap().is_none(), "late write restored credentials after logout");
            }
        });
    }
}
