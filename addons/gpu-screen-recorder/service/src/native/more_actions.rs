//! Changes made in the page "More settings".
use super::{
    game::Game,
    more::{web_codec, Level, BITRATE_FIELD, BITRATE_KBPS, ID, REPLAY_FIELD, REPLAY_SECONDS},
    Text,
};
use crate::service::{error, Service};
use peligames_addon_kit::protocol::RpcError;
use peligames_gpu_screen_recorder::capture::selection::Selection;
use serde_json::Value;
use std::ops::RangeInclusive;

pub(super) fn action(
    service: &Service,
    t: &Text,
    game: &Game,
    id: &str,
    value: &str,
) -> Result<Value, RpcError> {
    if id == "more.close" {
        service.native.go(game, |place| place.more = None);
        return Ok(Value::Null);
    }
    if !service.idle() || service.native.start.pending().is_some() {
        return Err(error(t.get("choices_locked")));
    }
    let level = match (id, value) {
        ("more.open", _) | ("more.level", "common") => Some(Level::Common),
        ("more.level", "advanced") => Some(Level::Advanced),
        _ => None,
    };
    if level.is_some() {
        service.native.go(game, |place| place.more = level);
        return Ok(Value::Null);
    }
    let number = |range: RangeInclusive<u32>| {
        let number = value.trim().parse().ok().filter(|n| range.contains(n));
        number.ok_or_else(|| {
            let (min, max) = (range.start().to_string(), range.end().to_string());
            error(t.with("number_refused", &[("min", &min), ("max", &max)]))
        })
    };
    match id {
        REPLAY_FIELD => {
            let seconds = number(REPLAY_SECONDS)? as u16;
            game.change(service, t, ID, |options| options.replay_seconds = seconds)?;
        }
        BITRATE_FIELD => {
            let bitrate = number(BITRATE_KBPS)?;
            game.change(service, t, ID, |options| {
                options.selection.bitrate_kbps = bitrate
            })?;
        }
        _ => {
            let fps = value.parse().unwrap_or_default();
            let known = set(id, value, fps).ok_or_else(|| error("Unknown capture setting"))?;
            game.change(service, t, ID, |options| known(&mut options.selection))?;
        }
    }
    Ok(Value::Null)
}

/// The change that a list of this page makes; the shared contract refuses unknown values.
fn set<'a>(id: &str, value: &'a str, fps: u16) -> Option<Box<dyn FnOnce(&mut Selection) + 'a>> {
    let value = value.to_owned();
    Some(match id {
        "more.resolution" => Box::new(|s| s.resolution = value),
        "more.frame-rate" => Box::new(move |s| s.fps = fps),
        "more.detail" => Box::new(|s| s.quality_preset = value),
        "more.sound-source" => Box::new(|s| s.output_source = value),
        "more.microphone-source" => Box::new(|s| s.input_source = value),
        "more.codec" => Box::new(|s| s.codec = value),
        "more.rate-control" => Box::new(|s| s.rate_control = value),
        "more.format" => Box::new(|s| {
            if value == "webm" && !web_codec(&s.codec) {
                s.codec = "auto".into();
            }
            s.format = value;
        }),
        _ => return None,
    })
}
