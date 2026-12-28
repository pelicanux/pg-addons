//! Asking the official releases, with reasons that the interface explains.
use crate::Failure;
use peligames_addon_kit::managed::Origin;
use std::sync::Arc;

pub(crate) async fn receive(
    origin: &dyn Origin,
    url: &str,
    limit: u64,
    arrived: impl Fn(u64, Option<u64>) + Send + Sync + 'static,
) -> Result<Vec<u8>, Failure> {
    let answer = origin.get(url, limit, Arc::new(arrived)).await;
    let file = answer.map_err(|reason| match reason.as_str() {
        peligames_web_origin::TOO_LARGE => Failure::Package,
        _ => Failure::Network,
    })?;
    Ok(file.content)
}
