use crate::{Service, view::t};
use peligames_addon_kit::native_ui::{PreviewFrame, PreviewLine};
use peligames_desktop::{
    DesktopServices,
    monitoring::{self as model, Settings},
};
use std::sync::mpsc;

impl Service {
    pub(super) fn toggle_system_preview(&mut self, desktop: &DesktopServices) {
        if self.preview_task.is_some() {
            return;
        }
        self.preview_error = None;
        let desktop = desktop.clone();
        let (send, receive) = mpsc::channel();
        match std::thread::Builder::new()
            .name("mangohud-preview".into())
            .spawn(move || {
                let _ = send.send(toggle(&desktop));
            }) {
            Ok(_) => self.preview_task = Some(receive),
            Err(error) => self.preview_error = Some(error.to_string()),
        }
    }

    pub(super) fn refresh_preview(&mut self, desktop: &DesktopServices) {
        if let Some(task) = &self.preview_task {
            match task.try_recv() {
                Ok(Ok(running)) => self.preview = running,
                Ok(Err(error)) => self.preview_error = Some(error),
                Err(mpsc::TryRecvError::Empty) => return,
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.preview_error = Some("O teste do MangoHud foi interrompido.".into());
                }
            }
            self.preview_task = None;
        }
        if self.preview {
            match desktop.monitoring_preview("status", None) {
                Ok(status) => self.preview = status.running,
                Err(error) => self.preview_error = Some(error),
            }
        }
    }
}

fn toggle(desktop: &DesktopServices) -> Result<bool, String> {
    if desktop.monitoring_preview("status", None)?.running {
        desktop.monitoring_stop_preview();
        return Ok(false);
    }
    let settings = desktop.monitoring_profile()?.settings;
    Ok(desktop.monitoring_preview("start", Some(settings))?.running)
}

pub fn frame(settings: &Settings, pt: bool) -> PreviewFrame {
    let on = |key| model::enabled(settings, key);
    let color = |key| u32::from_str_radix(&model::text(settings, key), 16).unwrap_or(0xffffff);
    let mut lines = Vec::new();
    let mut line = |label: &str, value: &str, color_key| {
        lines.push(PreviewLine {
            label: label.into(),
            value: value.into(),
            color: color(color_key),
        });
    };
    for id in model::order(settings) {
        match id.as_str() {
            "custom_text_center" => {
                let title = model::text(settings, "custom_text_center");
                if !title.is_empty() {
                    line(&title, "", "text_color");
                }
            }
            "cpu" if on("cpu_stats") => {
                let details = sensor_values(
                    settings,
                    &[
                        ("cpu_stats", "46%"),
                        ("cpu_temp", "58 °C"),
                        ("cpu_mhz", "4795 MHz"),
                        ("cpu_power", "63 W"),
                    ],
                );
                line("CPU", &details, "cpu_color");
            }
            "core_load" if on("core_load") => {
                line(t(pt, "Núcleos", "Cores"), "43% · 51% · 46%", "cpu_color")
            }
            "gpu" if on("gpu_stats") => {
                let details = sensor_values(
                    settings,
                    &[
                        ("gpu_stats", "82%"),
                        ("gpu_temp", "65 °C"),
                        ("gpu_core_clock", "2474 MHz"),
                        ("gpu_power", "230 W"),
                        ("gpu_fan", "1510 RPM"),
                    ],
                );
                line("GPU", &details, "gpu_color");
            }
            "vram" if on("vram") => line("VRAM", "9.4 GiB", "vram_color"),
            "ram" if on("ram") => line(
                "RAM",
                if on("swap") {
                    "12.7 GiB · Swap 0.3 GiB"
                } else {
                    "12.7 GiB"
                },
                "ram_color",
            ),
            "fps" if on("fps") || on("frametime") => {
                let value = match (on("fps"), on("frametime")) {
                    (true, true) => "131 · 7.6 ms",
                    (true, false) => "131",
                    _ => "7.6 ms",
                };
                line(if on("fps") { "FPS" } else { "ms" }, value, "text_color");
                if on("show_fps_limit") {
                    line(
                        t(pt, "Limite", "Limit"),
                        &model::number(settings, "fps_limit").to_string(),
                        "text_color",
                    );
                }
            }
            "frame_count" if on("frame_count") => {
                line(t(pt, "Quadros", "Frames"), "10582", "text_color")
            }
            "fps_metrics" => {
                let metrics = model::text(settings, id.as_str());
                for (key, label, value) in [
                    ("avg", "AVG", "122 FPS"),
                    ("0.01", "1% Low", "93 FPS"),
                    ("0.001", "0.1% Low", "72 FPS"),
                ] {
                    if metrics.split(',').any(|metric| metric == key) {
                        line(label, value, "text_color");
                    }
                }
            }
            "resolution" if on("resolution") => line(
                t(pt, "Resolução", "Resolution"),
                "2560 × 1440",
                "text_color",
            ),
            "display_server" if on("display_server") => {
                line(t(pt, "Servidor", "Display"), "Wayland", "text_color")
            }
            "wine" if on("wine") => line("Proton", "GE-Proton", "text_color"),
            "winesync" if on("winesync") => line("Sync", "NTsync", "text_color"),
            "battery" if on("battery") => line(t(pt, "Bateria", "Battery"), "81%", "text_color"),
            "time" if on("time") => line(t(pt, "Hora", "Time"), "17:10", "text_color"),
            "network" if on("network") => {
                line(t(pt, "Rede", "Network"), "↓ 2.8 MB/s", "text_color")
            }
            "gamemode" if on("gamemode") => line("GameMode", "On", "text_color"),
            _ => {}
        }
    }
    if lines.is_empty() && !on("frame_timing") {
        lines.push(PreviewLine {
            label: t(pt, "Nenhum indicador", "No metrics").into(),
            value: String::new(),
            color: color("text_color"),
        });
    }
    PreviewFrame {
        position: model::text(settings, "position"),
        horizontal: on("horizontal"),
        font_scale: (model::number(settings, "font_size") as f32 / 24.0
            * if on("hud_compact") { 0.82 } else { 1.0 })
        .clamp(0.25, 4.0),
        background_color: color("background_color"),
        background_opacity: model::number(settings, "background_alpha").clamp(0., 1.) as f32,
        opacity: model::number(settings, "alpha").clamp(0., 1.) as f32,
        radius: model::number(settings, "round_corners").clamp(0., 32.) as f32,
        offset_x: model::number(settings, "offset_x").clamp(-200., 200.) as f32,
        offset_y: model::number(settings, "offset_y").clamp(-200., 200.) as f32,
        lines,
        graph_color: on("frame_timing").then(|| color("frametime_color")),
    }
}

fn sensor_values(settings: &Settings, metrics: &[(&str, &str)]) -> String {
    metrics
        .iter()
        .filter_map(|(key, value)| model::enabled(settings, key).then_some(*value))
        .collect::<Vec<_>>()
        .join(" · ")
}
