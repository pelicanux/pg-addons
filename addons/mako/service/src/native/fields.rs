//! Which control changes which setting, and what may change while the game is open.
use peligames_mako::{Failure, Settings};
use std::str::FromStr;

pub(super) const ENABLED: &str = "game.enabled";
pub(super) const MULTIPLIER: &str = "game.multiplier";
pub(super) const MODE: &str = "game.mode";
pub(super) const PAUSE: &str = "game.pause";
pub(super) const RESUME: &str = "game.resume";
pub(super) const GAME_DLL: &str = "game.dll";
pub(super) const ADAPTIVE: &str = "advanced.adaptive";
pub(super) const TARGET: &str = "advanced.target";
pub(super) const GENERATE: &str = "advanced.generate";
pub(super) const CAP: &str = "advanced.cap";
pub(super) const THRESHOLD: &str = "advanced.threshold";
pub(super) const FLOW: &str = "advanced.flow";
pub(super) const PERFORMANCE: &str = "advanced.performance";
pub(super) const ULTRA: &str = "advanced.ultra";
pub(super) const FP16: &str = "advanced.fp16";
pub(super) const GPU: &str = "advanced.gpu";
pub(super) const SCALING: &str = "advanced.scaling";
pub(super) const METHOD: &str = "advanced.method";
pub(super) const FACTOR: &str = "advanced.factor";
pub(super) const SHARPNESS: &str = "advanced.sharpness";
pub(super) const MODEL: &str = "advanced.model";
pub(super) const DLL: &str = "advanced.dll";
pub(super) const VERSION: &str = "advanced.version";

pub(super) const TARGET_RANGE: (u16, u16) = (10, 1000);
pub(super) const LIMIT_RANGE: (u16, u16) = (0, 1000);
pub(super) const FLOW_RANGE: (f32, f32) = (0.25, 1.);
pub(super) const FACTOR_RANGE: (f32, f32) = (1., 2.);
pub(super) const SHARPNESS_RANGE: (f32, f32) = (0., 1.);

/// MAKO reloads these while the game runs; the rest is read when the game opens.
pub(super) fn live(id: &str) -> bool {
    [
        MULTIPLIER,
        PAUSE,
        RESUME,
        ADAPTIVE,
        TARGET,
        GENERATE,
        CAP,
        THRESHOLD,
        FLOW,
        PERFORMANCE,
    ]
    .contains(&id)
}

/// Choices about the Lossless.dll: what can make it necessary, and the file itself.
pub(super) fn chooses_model(id: &str) -> bool {
    [SCALING, METHOD, MODEL, VERSION, GAME_DLL, DLL].contains(&id)
}

pub(super) fn set(settings: &mut Settings, id: &str, value: &str) -> Result<(), String> {
    match id {
        ENABLED => settings.enabled = parse(value)?,
        MULTIPLIER => settings.multiplier = parse(value)?,
        MODE => settings.mako_fg_mode = value.into(),
        PAUSE => settings.live_enabled = false,
        RESUME => settings.live_enabled = true,
        ADAPTIVE => settings.adaptive = parse(value)?,
        TARGET => settings.target_fps = typed(value, TARGET_RANGE, Settings::default().target_fps)?,
        GENERATE => settings.live_enabled = parse(value)?,
        CAP => settings.base_fps_cap = typed(value, LIMIT_RANGE, 0)?,
        THRESHOLD => settings.refresh_threshold = typed(value, LIMIT_RANGE, 0)?,
        FLOW => settings.flow_scale = parse(value)?,
        PERFORMANCE => settings.performance = parse(value)?,
        ULTRA => settings.ultra_performance = parse(value)?,
        FP16 => settings.allow_fp16 = parse(value)?,
        GPU => settings.gpu = value.into(),
        SCALING => settings.scaling_enabled = parse(value)?,
        METHOD => settings.scaling_method = value.into(),
        FACTOR => settings.scaling_factor = parse(value)?,
        SHARPNESS => settings.scaling_sharpness = parse(value)?,
        MODEL => settings.frame_generation_model = value.into(),
        VERSION => settings.runtime_version = value.into(),
        GAME_DLL | DLL => {
            if !peligames_mako::lossless_dll(value.as_ref()) {
                return Err(Failure::Dll.into());
            }
            settings.dll = value.into();
        }
        _ => return Err(format!("Unknown MAKO control: {id}")),
    }
    Ok(())
}

fn parse<T: FromStr>(value: &str) -> Result<T, String> {
    value.parse().map_err(|_| Failure::Settings.into())
}

/// A number typed by the person: an empty field goes back to the default and a value out of
/// reach stops at the limit.
fn typed(value: &str, (min, max): (u16, u16), default: u16) -> Result<u16, String> {
    if value.is_empty() {
        return Ok(default);
    }
    let number: f64 = parse(value)?;
    if !number.is_finite() {
        return Err(Failure::Settings.into());
    }
    Ok(number.round().clamp(min.into(), max.into()) as u16)
}
