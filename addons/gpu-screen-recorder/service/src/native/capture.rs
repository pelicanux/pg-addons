//! Tab "Record": what is happening now, the button that fits, and the three simple choices.
use super::{
    available, button, capture_errors, game::Game, more, presets, refusal::refuse, row,
    start::Problem, switch, Screen, Text,
};
use crate::service::{error, Service};
use peligames_addon_kit::{
    native_ui::{Category, Control, RadioChoice, StatusTone},
    protocol::RpcError,
};
use peligames_gpu_screen_recorder::capture::{selection::Selection, CaptureOptions};
use serde_json::Value;

pub(super) const ID: &str = "capture";
const ICON: &str = "matrix-screen";

pub(super) fn locked(t: &Text) -> Category {
    Category {
        enabled: false,
        ..super::category(t, ID, ICON, "recorder_missing", Vec::new())
    }
}

pub(super) fn category(screen: &Screen, game: &Game) -> Category {
    let t = screen.t;
    let mut controls = vec![card(screen, game)];
    if screen.capturing() {
        if game.owns(screen.status.game_key.as_deref())
            && screen.status.phase == "active"
            && screen.status.replay
        {
            controls.push(long_recording(t, screen.status.recording));
        }
        // The only sign that "Save replay" worked.
        controls.extend(last_video(screen, game));
        controls.push(Control::Text {
            label: String::new(),
            text: t.get("choices_locked"),
        });
    } else {
        controls.extend(choices(t, &game.options().selection));
        controls.push(more::button_row(t));
        controls.extend(last_video(screen, game));
    }
    super::category(t, ID, ICON, "", controls)
}

/// One line about the current state and only the buttons that make sense in it.
fn card(screen: &Screen, game: &Game) -> Control {
    let t = screen.t;
    let status = &screen.status;
    if status.phase != "idle" && !game.owns(status.game_key.as_deref()) {
        let name = status.game_name.as_deref().unwrap_or_default();
        return other_game(t, name, true);
    }
    match status.phase.as_str() {
        "starting" => {
            let portal = game.options().method == "portal"
                || screen.service.native.start.pending().is_some();
            let (title, hint) = if portal {
                ("choose_screen", "choose_screen_hint")
            } else {
                ("preparing", "preparing_hint")
            };
            return state_card(
                StatusTone::Accent,
                t.get(title),
                t.get(hint),
                vec![button(t, "capture.cancel", "cancel")],
            );
        }
        "active" if status.replay => {
            let title = if status.recording {
                "replay_recording"
            } else {
                "replay_on"
            };
            return state_card(
                StatusTone::Success,
                t.get(title),
                t.get("replay_on_hint"),
                vec![
                    button(t, "capture.replay.stop", "replay_stop"),
                    button(t, "capture.replay.save.primary", "replay_save"),
                ],
            );
        }
        "active" => {
            return state_card(
                StatusTone::Success,
                t.get("recording"),
                t.get("recording_hint"),
                vec![button(t, "capture.stop.primary", "stop_and_save")],
            );
        }
        _ => {}
    }
    match screen.service.native.start.pending() {
        Some(pending) if pending.key != game.key => return other_game(t, &pending.name, false),
        Some(_) => {
            return state_card(
                StatusTone::Accent,
                t.get("preparing"),
                t.get("preparing_hint"),
                Vec::new(),
            )
        }
        None => {}
    }
    match screen
        .service
        .native
        .start
        .problem(screen.service, &game.key)
    {
        Some(Problem::Start(failure)) => capture_errors::card(t, &failure),
        Some(Problem::Interrupted(detail)) => capture_errors::interrupted(t, &detail),
        None => {
            let seconds = t.duration(game.options().replay_seconds.into());
            state_card(
                StatusTone::Success,
                t.get("ready"),
                t.with("ready_hint", &[("duration", &seconds)]),
                vec![
                    button(t, "capture.record.primary", "record"),
                    button(t, "capture.replay.start", "replay_start"),
                ],
            )
        }
    }
}

fn state_card(tone: StatusTone, title: String, subtitle: String, actions: Vec<Control>) -> Control {
    Control::StatusCard {
        icon: ICON.into(),
        tone,
        title,
        subtitle,
        body: Vec::new(),
        actions,
    }
}

fn other_game(t: &Text, name: &str, stoppable: bool) -> Control {
    let stop = Control::Button {
        id: "capture.other.stop".into(),
        label: t.get("other_stop"),
        enabled: true,
        danger: true,
        confirmation: Some(t.with("other_stop_confirm", &[("game", name)])),
    };
    state_card(
        StatusTone::Muted,
        t.with("other_game", &[("game", name)]),
        t.get("other_game_hint"),
        stoppable.then_some(stop).into_iter().collect(),
    )
}

fn long_recording(t: &Text, recording: bool) -> Control {
    let action = if recording {
        button(t, "capture.long.stop", "stop_and_save")
    } else {
        button(t, "capture.long.start", "long_start")
    };
    row(t.get("long"), t.get("long_hint"), vec![action])
}

fn choices(t: &Text, selection: &Selection) -> Vec<Control> {
    let quality = presets::quality(selection);
    let sound = presets::sound(selection);
    let pills = |prefix: &str, ids: Vec<&'static str>| {
        ids.into_iter()
            .map(|id| RadioChoice {
                value: id.into(),
                label: t.get(&format!("{prefix}_{id}")),
                detail: t.get(&format!("{prefix}_{id}_hint")),
                enabled: true,
            })
            .collect::<Vec<_>>()
    };
    let custom = |shown: bool| shown.then_some(presets::CUSTOM);
    let mut controls = vec![
        row(
            t.get("quality"),
            String::new(),
            vec![Control::SegmentedOptions {
                id: "capture.quality".into(),
                value: quality.into(),
                choices: pills(
                    "quality",
                    presets::qualities()
                        .chain(custom(quality == presets::CUSTOM))
                        .collect(),
                ),
                enabled: true,
            }],
        ),
        row(
            t.get("sound"),
            String::new(),
            vec![Control::SegmentedOptions {
                id: "capture.sound".into(),
                value: sound.into(),
                choices: pills(
                    "sound",
                    ["game", "computer", "none"]
                        .into_iter()
                        .chain(custom(presets::custom_sound(selection)))
                        .collect(),
                ),
                enabled: true,
            }],
        ),
        row(
            t.get("microphone"),
            t.get("microphone_hint"),
            vec![switch("capture.microphone", selection.microphone)],
        ),
    ];
    if selection.microphone {
        controls.push(row(
            t.get("noise"),
            t.get("noise_hint"),
            vec![switch(
                "capture.noise",
                selection.microphone_noise_reduction,
            )],
        ));
    }
    controls
}

fn last_video(screen: &Screen, game: &Game) -> Option<Control> {
    let file = game.last_video(&screen.status)?;
    Some(row(
        screen.t.get("last_video"),
        file.file_name()?.to_string_lossy().into_owned(),
        vec![Control::FolderButton {
            label: screen.t.get("open_folder"),
            path: file.parent()?.into(),
        }],
    ))
}

pub(super) fn action(
    service: &Service,
    t: &Text,
    game: &Game,
    id: &str,
    value: &str,
) -> Result<Value, RpcError> {
    let session = |action: &str| {
        if !service.cancels(action) {
            available(service, t)?;
        }
        let (failed, over) = (t.get("capture_action_failed"), t.get("capture_over"));
        let (refusal, manager) = (service.native.refusal.clone(), service.manager.clone());
        let owner = Some(game.key.clone());
        service.session_action(action, move |detail| {
            // The game may have closed since the button was drawn.
            if manager.status().phase == "idle" {
                return over;
            }
            refusal.note(owner, ID, detail);
            failed
        })
    };
    match id {
        "capture.cancel" => {
            let canceled = session("stop");
            service.native.start.settle();
            return canceled;
        }
        "capture.stop.primary" | "capture.replay.stop" | "capture.other.stop" => {
            return session("stop")
        }
        "capture.replay.save.primary" => return session("save-replay"),
        "capture.long.start" => return session("start-recording"),
        "capture.long.stop" => return session("stop-recording"),
        _ => {}
    }
    if !service.idle() || service.native.start.pending().is_some() {
        return Err(error(t.get("choices_locked")));
    }
    let replay = service.native.start.replay();
    let checked = value == "true";
    match id {
        "capture.record.primary" => return start(service, t, game, game.options(), false),
        "capture.replay.start" => return start(service, t, game, game.options(), true),
        "capture.quality" => game.change(service, t, ID, |o| {
            presets::set_quality(&mut o.selection, value)
        })?,
        "capture.sound" => game.change(service, t, ID, |o| {
            presets::set_sound(&mut o.selection, value)
        })?,
        "capture.microphone" => {
            game.change(service, t, ID, |o| o.selection.microphone = checked)?
        }
        "capture.noise" => game.change(service, t, ID, |o| {
            o.selection.microphone_noise_reduction = checked
        })?,
        id => {
            // Every button of an error card changes what failed, if anything, and tries again.
            let fix = capture_errors::fix(id).ok_or_else(|| error("Unknown capture action"))?;
            let options = game.change(service, t, ID, |o| fix(&mut o.selection))?;
            return start(service, t, game, options, replay);
        }
    };
    Ok(Value::Null)
}

fn start(
    service: &Service,
    t: &Text,
    game: &Game,
    options: CaptureOptions,
    replay: bool,
) -> Result<Value, RpcError> {
    service
        .prepare(&options)
        .map_err(|detail| refuse(service, t, Some(game), ID, "settings_failed", detail))?;
    // Recording one monitor directly is not offered here, so the desktop always asks; the
    // saved choice stays for the day it is.
    let options = CaptureOptions {
        method: "portal".into(),
        ..options
    };
    if service.native.start.run(service, options, replay) {
        Ok(Value::Null)
    } else {
        Err(error(t.get("choices_locked")))
    }
}
