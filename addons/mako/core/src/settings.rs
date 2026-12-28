use crate::Failure;
use serde::{Deserialize, Serialize};
#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub backend: String,
    pub runtime_version: String,
    pub enabled: bool,
    pub overlay_enabled: bool,
    pub flatpak: bool,
    pub dll: String,
    pub frame_generation_model: String,
    pub mako_fg_mode: String,
    pub multiplier: u8,
    pub adaptive: bool,
    pub target_fps: u16,
    pub flow_scale: f32,
    pub performance: bool,
    pub gpu: String,
    pub base_fps_cap: u16,
    pub refresh_threshold: u16,
    pub ultra_performance: bool,
    pub allow_fp16: bool,
    pub live_enabled: bool,
    pub scaling_enabled: bool,
    pub scaling_method: String,
    pub scaling_factor: f32,
    pub scaling_sharpness: f32,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            backend: "mako".into(),
            runtime_version: String::new(),
            enabled: false,
            overlay_enabled: false,
            flatpak: false,
            dll: String::new(),
            frame_generation_model: "mako-fg".into(),
            mako_fg_mode: "balanced".into(),
            multiplier: 2,
            adaptive: false,
            target_fps: 60,
            flow_scale: 1.0,
            performance: false,
            gpu: String::new(),
            base_fps_cap: 0,
            refresh_threshold: 0,
            ultra_performance: false,
            allow_fp16: true,
            live_enabled: true,
            scaling_enabled: false,
            scaling_method: "native".into(),
            scaling_factor: 1.5,
            scaling_sharpness: 0.8,
        }
    }
}
pub fn check_settings(s: &Settings) -> Result<(), String> {
    if !["mako-fg", "lossless-scaling"].contains(&s.frame_generation_model.as_str()) || !["quality", "balanced", "performance", "extra-performance"].contains(&s.mako_fg_mode.as_str()) { return Err(Failure::Settings.into()); }
    if s.backend != "mako" {
        return Err(Failure::Settings.into());
    }
    if s.base_fps_cap > 1000
        || s.refresh_threshold > 1000
        || !s.scaling_factor.is_finite()
        || !(1.0..=2.0).contains(&s.scaling_factor)
        || !s.scaling_sharpness.is_finite()
        || !(0.0..=1.0).contains(&s.scaling_sharpness)
        || !["native", "mako", "ls1", "ls1-performance"].contains(&s.scaling_method.as_str())
        || !valid_pci_address(&s.gpu)
    {
        return Err(Failure::Settings.into());
    }
    if !(2..=5).contains(&s.multiplier)
        || !(10..=1000).contains(&s.target_fps)
        || !s.flow_scale.is_finite()
        || !(0.25..=1.0).contains(&s.flow_scale)
    {
        return Err(Failure::Settings.into());
    }
    Ok(())
}
pub use peligames_mod_config::pci::valid_pci_address;

pub fn requires_dll(s: &Settings) -> bool {
    let legacy = s.runtime_version.split('.').next().and_then(|v| v.parse::<u32>().ok()).is_some_and(|v| v < 5);
    legacy || s.frame_generation_model == "lossless-scaling" || (s.scaling_enabled && ["ls1", "ls1-performance"].contains(&s.scaling_method.as_str()))
}
