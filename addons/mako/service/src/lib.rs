//! MAKO service: the native interface, its background jobs and the launch entrypoint.
pub mod launcher;
mod native;

use peligames_addon_kit::{
    jobs::Jobs,
    managed::{Activity, Origin},
    protocol::{RpcError, ServiceCall},
};
use serde::Deserialize;
use serde_json::Value;
use std::sync::Arc;

fn error(message: impl Into<String>) -> RpcError {
    RpcError {
        code: -32000,
        message: message.into(),
    }
}
fn decode<T: serde::de::DeserializeOwned>(value: Value) -> Result<T, RpcError> {
    serde_json::from_value(value).map_err(|e| error(format!("Invalid MAKO request: {e}")))
}

#[derive(Deserialize)]
struct Job {
    id: u64,
}

pub struct Service {
    runtime: tokio::runtime::Runtime,
    jobs: Jobs,
    activity: Activity,
    origin: Arc<dyn Origin>,
    drafts: native::Drafts,
}
impl Service {
    pub fn new() -> std::io::Result<Self> {
        Self::with_origin(Arc::new(peligames_web_origin::Web))
    }
    /// The tests put another origin in the place of the network.
    fn with_origin(origin: Arc<dyn Origin>) -> std::io::Result<Self> {
        Ok(Self {
            runtime: tokio::runtime::Builder::new_multi_thread()
                .worker_threads(2)
                .enable_all()
                .build()?,
            jobs: Default::default(),
            activity: Default::default(),
            origin,
            drafts: Default::default(),
        })
    }
    pub fn handle(&self, method: &str, params: Value) -> Result<Value, RpcError> {
        let ServiceCall { host, request }: ServiceCall<Value> = decode(params)?;
        let root = host.component_directory;
        peligames_mako::files::check_directory(&root).map_err(|e| {
            let text = match request["context"]["language"].as_str() {
                Some(language) => native::Text::new(language),
                None => native::Text::system(),
            };
            error(text.explain(&e))
        })?;
        match method {
            "native.view" => native::view(self, &root, decode(request)?),
            "native.action" => native::action(self, &root, decode(request)?),
            "job.inspect" => {
                let status = self.jobs.status(decode::<Job>(request)?.id)?;
                serde_json::to_value(status).map_err(|e| error(e.to_string()))
            }
            _ => Err(RpcError {
                code: -32601,
                message: "Method not found".into(),
            }),
        }
    }
}
