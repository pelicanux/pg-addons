//! Standardized GPUI native UI provider for the standalone Nexus Mods add-on.
mod advanced_tab;
mod backup;
pub(crate) mod catalog;
mod connection;
mod controls;
mod covers;
mod deployment_job;
pub(crate) mod dialogs;
mod dispatch;
mod downloads_tab;
mod game_management;
mod hub;
pub(crate) mod install_sequence;
mod label_refresh;
mod local_time;
mod log_refresh;
mod mod_dialogs;
mod mods_tab;
mod order_tab;
mod profiles_tab;
mod site_links;
pub(crate) mod state;
mod unsupported;
mod usage_tab;
mod view;

#[cfg(test)]
mod tests;

use crate::commands::{api, nexus_busy};
use crate::{compat, nxm_ipc, tauri_shim};
use peligames_addon_kit::{
    jobs::Jobs,
    native_ui::{self as ui, View},
    protocol::{RpcError, ServiceContext},
};
use std::time::Duration;
use serde_json::{Value, json};
pub(crate) use state::{CatalogDraft, Subpage, UiState};

#[derive(Clone, Copy)]
pub(crate) struct UiText {
    pub pt: bool,
}

impl UiText {
    pub fn from_lang(lang: &str) -> Self {
        Self {
            pt: lang.starts_with("pt"),
        }
    }
    pub fn pick<'a>(&self, pt: &'a str, en: &'a str) -> &'a str {
        if self.pt { pt } else { en }
    }
}

pub struct Service {
    pub(crate) rt: tokio::runtime::Runtime,
    jobs: Jobs,
    install_job: Option<u64>,
    /// A mod on its way to the list or to its installation.
    arrival: Option<install_sequence::Arrival>,
    pub(crate) state: UiState,
}

impl Service {
    pub fn new() -> std::io::Result<Self> {
        let rt = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .worker_threads(4)
            .build()?;
        crate::tauri_shim::set_runtime_handle(rt.handle().clone());
        Ok(Self {
            rt,
            jobs: Jobs::default(),
            install_job: None,
            arrival: None,
            state: UiState::default(),
        })
    }

    pub fn handle(&mut self, method: &str, params: Value) -> Result<Value, RpcError> {
        match method {
            "native.view" => {
                let (host, req) = parse_request(params)?;
                compat::paths::set_component_directory(&host.component_directory);
                nxm_ipc::ensure_listener();
                let Some(_turn) = nexus_busy::turn(Duration::from_secs(1)) else {
                    return self.busy_view(&req.context);
                };
                nxm_ipc::drain_pending();
                deployment_job::settle_arrival(self);
                self.build_view(req)
            }
            "native.action" => {
                let (host, req) = parse_request(params)?;
                compat::paths::set_component_directory(&host.component_directory);
                nxm_ipc::ensure_listener();
                self.jobs.idle()?;
                if let Some(id) = self.install_job {
                    let status = self.jobs.status(id)?;
                    deployment_job::settle(self, &status);
                }
                // An ordinary installation is worth a wait; the host closes the service after 30 seconds.
                let turn = nexus_busy::turn(Duration::from_secs(10));
                if turn.is_none() && !self.only_filters(&req) {
                    let t = UiText::from_lang(&req.context.language);
                    return Err(rpc_err(t.pick(
                        "Um mod está sendo preparado ou instalado. Espere terminar e tente de novo.",
                        "A mod is being prepared or installed. Wait for it to finish and try again.",
                    )));
                }
                if turn.is_some() {
                    deployment_job::settle_arrival(self);
                }
                self.run_action(req)
            }
            "native.covers" => covers::answer(params),
            "job.inspect" => {
                let id = params
                    .pointer("/request/id")
                    .or_else(|| params.get("id"))
                    .and_then(Value::as_u64)
                    .ok_or_else(|| rpc_code(-32602, "Invalid job id"))?;
                let status = self.jobs.status(id)?;
                deployment_job::settle(self, &status);
                serde_json::to_value(status).map_err(|e| rpc_err(&e.to_string()))
            }
            _ => Err(rpc_code(-32601, "Unsupported method")),
        }
    }

    fn sync_active_game(&mut self, gid: &str) {
        if self.state.active_game_id.as_deref() != Some(gid) {
            self.state.active_game_id = Some(gid.to_string());
            self.state.install_sequence = None;
            self.state.subpage = None;
            self.state.plugins = Default::default();
            self.state.catalog = CatalogDraft::default();
            self.state.collection = Default::default();
            self.state.mod_filter.clear();
            self.state.mod_search_open = false;
            self.state.selecting_mods = false;
            self.state.selected_mods.clear();
        }
    }
}

pub(crate) fn safe_id(raw: &str) -> String {
    raw.bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || b"-_.:".contains(&b) {
                b as char
            } else {
                '_'
            }
        })
        .take(120)
        .collect()
}

pub(crate) fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    let b = bytes as f64;
    if bytes < 1024 {
        format!("{bytes} B")
    } else if b < MB {
        format!("{:.1} KB", b / KB)
    } else if b < GB {
        format!("{:.1} MB", b / MB)
    } else {
        format!("{:.2} GB", b / GB)
    }
}

pub(crate) fn rpc_err(msg: &str) -> RpcError {
    RpcError {
        code: -32000,
        message: msg.to_string(),
    }
}

pub(crate) fn rpc_code(code: i32, msg: &str) -> RpcError {
    RpcError {
        code,
        message: msg.to_string(),
    }
}

fn parse_request(params: Value) -> Result<(ServiceContext, ui::Request), RpcError> {
    let host: ServiceContext =
        serde_json::from_value(params.get("host").cloned().unwrap_or(Value::Null))
            .map_err(|_| rpc_code(-32602, "Invalid service context"))?;
    let request: ui::Request =
        serde_json::from_value(params.get("request").cloned().unwrap_or(Value::Null))
            .map_err(|_| rpc_code(-32602, "Invalid native request"))?;
    Ok((host, request))
}
