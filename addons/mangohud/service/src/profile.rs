use crate::Service;
use peligames_desktop::{
    DesktopServices,
    monitoring::{self, Settings, Spec},
};
use serde_json::{Value, json};

pub fn save(
    service: &mut Service,
    desktop: &DesktopServices,
    id: &str,
    value: &str,
) -> Result<(), String> {
    let mut settings = desktop.monitoring_profile()?.settings;
    match id {
        "profile.search" => {
            service.search = value.trim().to_owned();
            return Ok(());
        }
        "profile.open-save" | "profile.cancel-save" => {
            service.saving_preset = id == "profile.open-save";
            return Ok(());
        }
        "profile.select-preset" if value.is_empty() => return desktop.monitoring_unload_preset(),
        "profile.select-preset" => {
            settings = desktop.monitoring_load_preset(value)?;
            return refresh_preview(service, desktop, &settings);
        }
        "profile.save" => {
            let name = value.trim();
            if name.is_empty() {
                return Err("Informe um nome para o preset.".into());
            }
            desktop.monitoring_save_preset(name.to_owned(), settings)?;
            service.saving_preset = false;
            return Ok(());
        }
        "profile.remove" => {
            if let Some(preset) = desktop.monitoring_loaded_preset()? {
                desktop.monitoring_remove_preset(preset.name)?;
            }
            return Ok(());
        }
        "profile.style" => {
            if !monitoring::editor()
                .PRESETS
                .iter()
                .any(|preset| preset.id == value)
            {
                return Err("Estilo inválido.".into());
            }
            // Another starting point, not a change to the preset that was loaded.
            desktop.monitoring_unload_preset()?;
            settings = monitoring::apply_preset(value, &settings);
        }
        "profile.layout" => {
            if !matches!(value, "vertical" | "horizontal" | "compact") {
                return Err("Formato inválido.".into());
            }
            settings.insert("horizontal".into(), json!(value == "horizontal"));
            settings.insert("hud_compact".into(), json!(value == "compact"));
        }
        "profile.order" => {
            if !matches!(value, "fps-first" | "hardware-first") {
                return Err("Ordem inválida.".into());
            }
            settings.insert("launcher_hud_order".into(), json!(value));
            settings.insert("launcher_hud_custom_order".into(), json!(""));
        }
        "profile.reset" => {
            desktop.monitoring_unload_preset()?;
            settings = monitoring::defaults();
        }
        "profile.reset-appearance" => settings = monitoring::appearance_defaults(&settings),
        "profile.move-group" | "profile.move-block" => {
            let (from, to) = value.split_once(':').ok_or("Ordem inválida.")?;
            let order = if id == "profile.move-group" {
                let groups = monitoring::editor().GROUPS;
                if ![from, to]
                    .into_iter()
                    .all(|id| groups.iter().any(|group| group.id == id))
                {
                    return Err("Grupo inválido.".into());
                }
                monitoring::move_group(&settings, from, to)
            } else {
                let blocks = monitoring::blocks();
                if ![from, to]
                    .into_iter()
                    .all(|id| blocks.iter().any(|block| block.id == id))
                {
                    return Err("Bloco inválido.".into());
                }
                monitoring::move_block(&settings, from, to)
            };
            settings.insert("launcher_hud_custom_order".into(), json!(order));
        }
        id if id.starts_with("group.") => {
            let (from, to) = id
                .trim_start_matches("group.")
                .split_once('.')
                .ok_or("Ordem de grupos inválida.")?;
            let groups = monitoring::editor().GROUPS;
            if ![from, to]
                .into_iter()
                .all(|id| groups.iter().any(|group| group.id == id))
            {
                return Err("Grupo inválido.".into());
            }
            let order = monitoring::move_group(&settings, from, to);
            settings.insert("launcher_hud_custom_order".into(), json!(order));
        }
        "metric.fps_metrics" => {
            let value = if value == "true" { "avg,0.01" } else { "" };
            settings.insert("fps_metrics".into(), json!(value));
        }
        "profile.palette" => {
            if value.is_empty() {
                return Ok(());
            }
            let palette = monitoring::editor()
                .PALETTES
                .into_iter()
                .find(|palette| palette.name == value)
                .ok_or("Paleta inválida.")?;
            let colors = [
                "text_color",
                "gpu_color",
                "cpu_color",
                "ram_color",
                "vram_color",
            ];
            if let Some(gpu_color) = palette.colors.get(1) {
                settings.insert("frametime_color".into(), json!(gpu_color));
            }
            for (key, color) in colors.into_iter().zip(palette.colors) {
                if settings.contains_key(key) {
                    settings.insert(key.into(), json!(color));
                }
            }
        }
        _ => {
            let key = match id {
                "preview.position" => "position",
                "profile.fps-cycle" => "launcher_fps_limits",
                "profile.fps-limit" => "fps_limit",
                _ => id
                    .strip_prefix("config.")
                    .or_else(|| id.strip_prefix("field."))
                    .or_else(|| id.strip_prefix("metric."))
                    .ok_or("Opção desconhecida.")?,
            };
            let spec = monitoring::specs()
                .into_iter()
                .find(|spec| spec.key == key)
                .ok_or("Opção desconhecida.")?;
            let custom_limit;
            let value = if id == "profile.fps-limit" && value == "other" {
                let current = monitoring::number(&settings, "fps_limit") as u32;
                custom_limit = if monitoring::editor()
                    .LIMITS
                    .iter()
                    .any(|(preset, _)| *preset == current)
                {
                    "90".to_owned()
                } else {
                    current.to_string()
                };
                &custom_limit
            } else {
                value
            };
            let parsed = parse(&spec, &settings, value)?;
            if key == "fps_limit" {
                settings.insert("launcher_fps_limits".into(), json!(""));
            }
            settings.insert(spec.key, parsed);
        }
    }
    desktop.monitoring_save(&settings)?;
    refresh_preview(service, desktop, &settings)
}

fn refresh_preview(
    service: &Service,
    desktop: &DesktopServices,
    settings: &Settings,
) -> Result<(), String> {
    if service.preview {
        desktop.monitoring_update_preview(settings)?;
    }
    Ok(())
}

fn parse(spec: &Spec, settings: &Settings, value: &str) -> Result<Value, String> {
    let invalid = || format!("Valor inválido para {}.", spec.label);
    match spec.kind.as_str() {
        "toggle" => value
            .parse::<bool>()
            .map(Value::Bool)
            .map_err(|_| invalid()),
        "number" => {
            let n = value
                .trim()
                .parse::<f64>()
                .ok()
                .filter(|n| {
                    n.is_finite()
                        && spec.min.is_none_or(|min| *n >= min)
                        && spec.max.is_none_or(|max| *n <= max)
                })
                .ok_or_else(invalid)?;
            if spec.default.is_u64() && n >= 0.0 && n.fract() == 0.0 {
                Ok(json!(n as u64))
            } else {
                Ok(json!(n))
            }
        }
        "select"
            if !spec
                .values
                .as_ref()
                .is_some_and(|values| values.iter().any(|v| v == value)) =>
        {
            Err(invalid())
        }
        "shortcut" => {
            if let Some(conflict) = monitoring::shortcut_conflict(&spec.key, value, settings) {
                return Err(conflict);
            }
            Ok(json!(value))
        }
        "color" => {
            let hex = value.trim().trim_start_matches('#');
            if hex.len() == 6 && hex.bytes().all(|b| b.is_ascii_hexdigit()) {
                Ok(json!(hex.to_string()))
            } else {
                Err(invalid())
            }
        }
        _ => {
            if value.len() > 1024 || value.chars().any(char::is_control) {
                return Err(invalid());
            }
            Ok(json!(value.trim()))
        }
    }
}
