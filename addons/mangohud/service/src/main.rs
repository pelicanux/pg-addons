mod benchmark;
mod editor;
mod game;
mod preview;
mod profile;
#[cfg(test)]
mod tests;
mod view;

use editor::EditorTab;
use peligames_addon_kit::{
    manifest::Manifest,
    native_ui::{self as ui, Request},
    protocol::{RpcError, ServiceCall},
    service::serve,
};
use peligames_desktop::DesktopServices;
use serde_json::{Value, json};
use std::{io, sync::mpsc};

#[derive(Default)]
struct Service {
    desktop: Option<DesktopServices>,
    benchmarks: benchmark::Benchmarks,
    preview: bool,
    preview_task: Option<mpsc::Receiver<Result<bool, String>>>,
    preview_error: Option<String>,
    search: String,
    hub_tab: EditorTab,
    game_tab: EditorTab,
    saving_preset: bool,
    game_id: Option<String>,
    gpus: Option<Vec<peligames_desktop::monitoring::GpuInfo>>,
}

impl Drop for Service {
    fn drop(&mut self) {
        if let Some(desktop) = &self.desktop {
            desktop.monitoring_stop_preview();
        }
    }
}

impl Service {
    fn request(&mut self, method: &str, params: Value) -> Result<Value, String> {
        let call: ServiceCall<Request> =
            serde_json::from_value(params).map_err(|e| e.to_string())?;
        let component = &call.host.component_directory;
        if !component.is_absolute() || !component.ends_with("components/addons/mangohud") {
            return Err("Diretório do add-on inválido.".into());
        }
        let root = component
            .ancestors()
            .nth(3)
            .ok_or("Diretório do add-on indisponível.")?;
        let desktop = match &self.desktop {
            Some(existing) if existing.root() == root => existing.clone(),
            Some(_) => return Err("Diretório do add-on mudou durante a sessão.".into()),
            None => {
                let opened = DesktopServices::open(root.to_path_buf())?;
                self.desktop = Some(opened.clone());
                opened
            }
        };
        let Request { context, action } = call.request;
        if context.game_id.is_some() && self.game_id != context.game_id {
            self.game_id = context.game_id.clone();
            self.benchmarks = Default::default();
        }

        match (method, action) {
            ("native.view", None) => {
                self.gpus
                    .get_or_insert_with(|| desktop.monitoring_gpus().unwrap_or_default());
                self.refresh_preview(&desktop);
                if context.game_id.is_some() {
                    self.benchmarks.initialize(&desktop, &context);
                }
                let result = self.view(&desktop, &context)?;
                ui::validate(&result)?;
                serde_json::to_value(result).map_err(|e| e.to_string())
            }
            ("native.action", Some(action)) => self.action(&desktop, &context, action),
            _ => Err("Operação do MangoHud desconhecida.".into()),
        }
    }

    fn action(
        &mut self,
        desktop: &DesktopServices,
        context: &ui::Context,
        action: ui::Action,
    ) -> Result<Value, String> {
        let value = action.value.as_deref().unwrap_or_default();
        if action.id == "profile.reset" && context.game_id.is_some() {
            return Err(view::t(context.language.starts_with("pt"),
                "Redefina o perfil global no Add-on Hub.",
                "Reset the global profile from the Add-on Hub.").into());
        }
        match action.id.as_str() {
            "editor.mode" => {
                let in_game = context.game_id.is_some();
                let tab = match value {
                    "basic" => EditorTab::Basic,
                    "advanced" => EditorTab::Advanced,
                    "installation" if !in_game => EditorTab::Installation,
                    _ => return Err("Aba do MangoHud indisponível.".into()),
                };
                if in_game {
                    self.game_tab = tab;
                } else {
                    self.hub_tab = tab;
                }
            }
            "component.check" => self.gpus = None,
            "component.install" => return Ok(json!({"install_system_component": "mangohud"})),
            "preview.toggle" => self.toggle_system_preview(desktop),
            id if id.starts_with("benchmark.") && context.game_id.is_some() => {
                self.benchmarks.action(desktop, context, id, value)?;
            }
            id if id.starts_with("game.") => game::save(desktop, context, id, value)?,
            id => profile::save(self, desktop, id, value)?,
        }
        Ok(json!({}))
    }
}

fn main() -> io::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    if let Some(status) = peligames_desktop::monitoring::run_log_collector(&args) {
        std::process::exit(status);
    }
    let manifest: Manifest = serde_json::from_str(include_str!("../../manifest.native.json"))
        .expect("valid bundled MangoHud manifest");
    if args.get(1).map(String::as_str) == Some("--package-info") {
        println!(
            "{}",
            serde_json::to_string(&manifest).expect("valid package identity")
        );
        return Ok(());
    }
    let mut service = Service::default();
    serve(
        io::stdin().lock(),
        io::stdout().lock(),
        &manifest,
        |method, params| {
            service.request(method, params).map_err(|message| RpcError {
                code: -32000,
                message,
            })
        },
    )
}
