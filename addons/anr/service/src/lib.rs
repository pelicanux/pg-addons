//! Apex Neural Rendering in Windows games: frame generation, its OptiScaler and nr-record.
mod component;
mod download;
mod failure;
#[cfg(test)]
mod fixture;
mod game;
mod ini;
mod install;
mod native;
mod origin;
mod recorder;

use peligames_addon_kit::{
    jobs::Jobs,
    managed::Activity,
    protocol::{RpcError, ServiceCall},
};
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::Value;
use std::{io, sync::Arc};

pub struct Service {
    runtime: tokio::runtime::Runtime,
    jobs: Jobs,
    activity: Activity,
    origin: Arc<dyn origin::Origin>,
    pages: native::Pages,
}

#[derive(Deserialize)]
struct Job {
    id: u64,
}

impl Service {
    pub fn new() -> io::Result<Self> {
        Self::with_origin(Arc::new(origin::GitHub))
    }

    fn with_origin(origin: Arc<dyn origin::Origin>) -> io::Result<Self> {
        Ok(Self {
            runtime: tokio::runtime::Builder::new_multi_thread()
                .worker_threads(2)
                .enable_all()
                .build()?,
            jobs: Jobs::default(),
            activity: Activity::default(),
            origin,
            pages: Default::default(),
        })
    }

    pub fn handle(&mut self, method: &str, value: Value) -> Result<Value, RpcError> {
        let ServiceCall { host, request }: ServiceCall<Value> = params(value)?;
        let root = host.component_directory;
        if !root.is_absolute() {
            return Err(error("Invalid managed component directory"));
        }
        match method {
            "native.view" => native::view(self, &root, params(request)?),
            "native.action" => native::action(self, root, params(request)?),
            "job.inspect" => {
                let Job { id } = params(request)?;
                encode(&self.jobs.status(id)?)
            }
            _ => Err(RpcError {
                code: -32601,
                message: "Method not found".into(),
            }),
        }
    }
}

fn params<T: DeserializeOwned>(value: Value) -> Result<T, RpcError> {
    serde_json::from_value(value).map_err(|_| RpcError {
        code: -32602,
        message: "Invalid request parameters".into(),
    })
}

fn encode(value: &impl serde::Serialize) -> Result<Value, RpcError> {
    serde_json::to_value(value).map_err(|e| error(e.to_string()))
}

fn error(message: impl Into<String>) -> RpcError {
    RpcError {
        code: -32000,
        message: message.into(),
    }
}
