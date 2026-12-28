use crate::account_oauth::NexusAccount;
use crate::oauth;

pub type Browser = std::sync::Arc<dyn Fn(String) -> Result<(), String> + Send + Sync>;

pub async fn connect_nexus_oauth(
    browser: Browser,
    language: Option<String>,
) -> Result<NexusAccount, String> {
    oauth::connect_nexus_oauth(browser, language).await
}

pub fn status() -> bool {
    futures_pending()
}

fn futures_pending() -> bool {
    tokio::task::block_in_place(|| {
        tokio::runtime::Handle::current().block_on(async { oauth::nexus_oauth_status().await.pending })
    })
}
