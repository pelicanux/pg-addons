//! From a failure to a card that says what to do about it.
use super::{button, Text};
use peligames_addon_kit::native_ui::{Control, StatusTone};
use peligames_gpu_screen_recorder::{
    capture::selection::Selection,
    failure::{Failure, FailureKind},
};

const RETRY: &str = "capture.retry";
const COMPUTER_SOUND: &str = "capture.fix.sound.primary";
const AUTOMATIC_CODEC: &str = "capture.fix.codec.primary";
const PLAIN_MICROPHONE: &str = "capture.fix.noise.primary";
/// The recorder log can be long; its end has the reason.
const DETAIL_CHARS: usize = 1500;

pub(super) fn card(t: &Text, failure: &Failure) -> Control {
    let (key, fix) = match failure.kind {
        FailureKind::GameAudio => ("error_sound", Some((COMPUTER_SOUND, "fix_sound"))),
        FailureKind::Portal => ("error_portal", None),
        FailureKind::Codec => ("error_codec", Some((AUTOMATIC_CODEC, "fix_codec"))),
        FailureKind::Encoder => ("error_encoder", None),
        FailureKind::NoiseReduction => ("error_noise", Some((PLAIN_MICROPHONE, "fix_noise"))),
        FailureKind::Timeout => ("error_timeout", None),
        FailureKind::Busy => ("error_busy", None),
        _ => return problem(t, "error_start", Some(&failure.message), None),
    };
    problem(t, key, None, fix)
}

pub(super) fn interrupted(t: &Text, detail: &str) -> Control {
    problem(t, "error_interrupted", Some(detail), None)
}

fn problem(t: &Text, key: &str, detail: Option<&str>, fix: Option<(&str, &str)>) -> Control {
    let mut actions = vec![button(t, RETRY, "retry")];
    actions.extend(fix.map(|(id, label)| button(t, id, label)));
    Control::StatusCard {
        icon: "runner-warning".into(),
        tone: StatusTone::Danger,
        title: t.get(key),
        subtitle: t.get(&format!("{key}_hint")),
        body: detail
            .map(|detail| Control::Info {
                id: "capture.error.detail".into(),
                text: tail(detail),
            })
            .into_iter()
            .collect(),
        actions,
    }
}

pub(super) fn tail(detail: &str) -> String {
    let detail = detail.trim();
    let skipped = detail.chars().count().saturating_sub(DETAIL_CHARS);
    detail.chars().skip(skipped).collect()
}

/// What a button of the card changes before trying again.
pub(super) fn fix(id: &str) -> Option<fn(&mut Selection)> {
    match id {
        RETRY => Some(|_| {}),
        COMPUTER_SOUND => Some(|selection| super::presets::set_sound(selection, "computer")),
        AUTOMATIC_CODEC => Some(|selection| selection.codec = "auto".into()),
        PLAIN_MICROPHONE => Some(|selection| selection.microphone_noise_reduction = false),
        _ => None,
    }
}
