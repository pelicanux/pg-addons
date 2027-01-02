//! Where the official packages come from. The tests put another origin in its place.
use crate::failure::{Failure, Result};
use serde::Deserialize;
use std::{future::Future, pin::Pin, sync::Arc, time::Duration};

const RELEASES: &str = "https://api.github.com/repos/apex-compute/ANR/releases";
const LIST_LIMIT: u64 = 4 * 1024 * 1024;

#[derive(Clone, Deserialize)]
pub struct Asset {
    pub name: String,
    pub browser_download_url: String,
    /// In bytes; 0 when the origin does not say.
    #[serde(default)]
    pub size: u64,
}

#[derive(Clone, Deserialize)]
pub struct Release {
    #[serde(default)]
    pub draft: bool,
    pub tag_name: String,
    pub assets: Vec<Asset>,
}

impl Release {
    pub fn asset(&self, matches: impl Fn(&str) -> bool) -> Option<&Asset> {
        self.assets.iter().find(|asset| matches(&asset.name))
    }
}

pub type Answer<T> = Pin<Box<dyn Future<Output = Result<T>> + Send>>;
/// Receives the size of each part that arrives.
pub type Arrived = Arc<dyn Fn(u64) + Send + Sync>;

pub trait Origin: Send + Sync {
    /// Newest first.
    fn releases(&self) -> Answer<Vec<Release>>;
    /// Refuses more than `limit` bytes.
    fn file(&self, url: String, limit: u64, arrived: Arrived) -> Answer<Vec<u8>>;
}

pub struct GitHub;

impl Origin for GitHub {
    fn releases(&self) -> Answer<Vec<Release>> {
        Box::pin(async {
            let answer = get(RELEASES, LIST_LIMIT, Arc::new(|_| {}));
            let list = tokio::time::timeout(Duration::from_secs(20), answer)
                .await
                .map_err(|error| Failure::Network(error.to_string()))??;
            serde_json::from_slice(&list).map_err(|e| Failure::Network(e.to_string()))
        })
    }

    fn file(&self, url: String, limit: u64, arrived: Arrived) -> Answer<Vec<u8>> {
        Box::pin(async move { get(&url, limit, arrived).await })
    }
}

/// As long as it takes, while something arrives.
async fn get(url: &str, limit: u64, arrived: Arrived) -> Result<Vec<u8>> {
    let network = |error: reqwest::Error| Failure::Network(error.to_string());
    let too_large = || Failure::Package("larger than the size limit".into());
    let client = reqwest::Client::builder()
        .user_agent("PeliGames")
        .connect_timeout(Duration::from_secs(20))
        .read_timeout(Duration::from_secs(60))
        .build()
        .map_err(network)?;
    let mut response = client
        .get(url)
        .send()
        .await
        .and_then(reqwest::Response::error_for_status)
        .map_err(network)?;
    if response.content_length().is_some_and(|size| size > limit) {
        return Err(too_large());
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(network)? {
        if bytes.len() as u64 + chunk.len() as u64 > limit {
            return Err(too_large());
        }
        bytes.extend_from_slice(&chunk);
        arrived(chunk.len() as u64);
    }
    Ok(bytes)
}
