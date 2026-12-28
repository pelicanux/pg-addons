//! Page "More settings": what almost nobody needs, split into common and advanced.
use super::{choice, game::Game, row, Screen, Text};
use peligames_addon_kit::native_ui::{Choice, Control, Section, Subpage};
use peligames_gpu_screen_recorder::capture::{
    selection::{AudioSources, EncoderSupport, Selection, Source},
    CaptureOptions,
};
use std::ops::RangeInclusive;

pub(super) const ID: &str = "more";
pub(super) const REPLAY_FIELD: &str = "more.replay-seconds";
pub(super) const BITRATE_FIELD: &str = "more.bitrate";
pub(super) const REPLAY_SECONDS: RangeInclusive<u32> = 1..=900;
pub(super) const BITRATE_KBPS: RangeInclusive<u32> = 1000..=200_000;
const FRAME_RATES: [u16; 8] = [24, 30, 60, 90, 120, 144, 165, 240];

#[derive(Clone, Copy, Default, PartialEq)]
pub(super) enum Level {
    #[default]
    Common,
    Advanced,
}

impl Level {
    fn id(self) -> &'static str {
        match self {
            Self::Common => "common",
            Self::Advanced => "advanced",
        }
    }
}

pub(super) fn button_row(t: &Text) -> Control {
    Control::Inline {
        controls: vec![Control::LabeledButton {
            id: "more.open".into(),
            label: t.get("more"),
            icon: "sliders".into(),
            enabled: true,
            danger: false,
            quiet: true,
            stretch: false,
            confirmation: None,
        }],
    }
}

pub(super) fn page(screen: &Screen, game: &Game, level: Level) -> Subpage {
    let t = screen.t;
    let options = game.options();
    let mut sections = vec![section(
        String::new(),
        vec![Control::Segmented {
            id: "more.level".into(),
            value: level.id().into(),
            choices: [Level::Common, Level::Advanced]
                .map(|level| choice(level.id(), t.get(&format!("level_{}", level.id()))))
                .into(),
        }],
    )];
    match level {
        Level::Common => sections.extend(common(screen, &options)),
        Level::Advanced => sections.push(advanced(screen, &options.selection)),
    }
    screen.service.native.refusal.show(t, ID, &mut sections);
    Subpage {
        title: t.get("more"),
        subtitle: game.name.clone(),
        back_id: "more.close".into(),
        back_label: t.get("back"),
        // Without the tabs beside it: they would not answer while this page is open.
        fullscreen: true,
        sections,
        ..Default::default()
    }
}

fn section(title: String, controls: Vec<Control>) -> Section {
    Section {
        title,
        controls,
        ..Default::default()
    }
}

fn common(screen: &Screen, options: &CaptureOptions) -> Vec<Section> {
    let t = screen.t;
    let selection = &options.selection;
    let mut image = vec![
        row(
            t.get("resolution"),
            String::new(),
            vec![select(
                "more.resolution",
                &selection.resolution,
                [
                    ("0x0", t.get("no_limit")),
                    ("854x480", "480p".into()),
                    ("1280x720", "720p".into()),
                    ("1920x1080", "1080p".into()),
                    ("2560x1440", "1440p".into()),
                    ("3840x2160", "4K".into()),
                ]
                .map(|(value, label)| choice(value, label))
                .into(),
            )],
        ),
        row(
            t.get("frame_rate"),
            String::new(),
            vec![select(
                "more.frame-rate",
                &selection.fps.to_string(),
                FRAME_RATES
                    .map(|fps| fps.to_string())
                    .map(|fps| choice(&fps, fps.clone()))
                    .into(),
            )],
        ),
    ];
    if selection.rate_control != "cbr" {
        image.push(row(
            t.get("detail"),
            String::new(),
            vec![named_select(
                t,
                "more.detail",
                "detail",
                &selection.quality_preset,
                &["medium", "high", "very_high", "ultra"],
            )],
        ));
    }
    let mut sections = vec![
        section(
            t.get("replay"),
            vec![row(
                t.get("replay_seconds"),
                t.get("replay_seconds_hint"),
                vec![number(
                    REPLAY_FIELD,
                    options.replay_seconds.into(),
                    REPLAY_SECONDS,
                    1,
                )],
            )],
        ),
        section(t.get("image"), image),
    ];
    let sound = sound(screen, selection);
    if !sound.is_empty() {
        sections.push(section(t.get("sound"), sound));
    }
    sections
}

fn sound(screen: &Screen, selection: &Selection) -> Vec<Control> {
    let t = screen.t;
    if !selection.desktop_audio && !selection.microphone {
        return Vec::new();
    }
    let AudioSources {
        outputs,
        inputs,
        applications,
    } = screen.service.native.audio().unwrap_or_default();
    let mut rows = Vec::new();
    if selection.desktop_audio {
        let known = vec![
            choice("game:auto", t.get("sound_game")),
            choice("default_output", t.get("sound_computer")),
        ];
        let sources = outputs.into_iter().chain(applications);
        rows.push(row(
            t.get("sound_source"),
            t.get("sound_source_hint"),
            vec![source_select(
                t,
                "more.sound-source",
                &selection.output_source,
                known,
                sources,
            )],
        ));
    }
    if selection.microphone {
        let known = vec![choice("default_input", t.get("microphone_default"))];
        rows.push(row(
            t.get("microphone_source"),
            String::new(),
            vec![source_select(
                t,
                "more.microphone-source",
                &selection.input_source,
                known,
                inputs.into_iter(),
            )],
        ));
    }
    rows
}

/// Names of the default sources come from the catalogs, never from the recorder. A saved
/// source that is not connected or not playing now stays in the list.
fn source_select(
    t: &Text,
    id: &str,
    saved: &str,
    mut choices: Vec<Choice>,
    sources: impl Iterator<Item = Source>,
) -> Control {
    for source in sources {
        if choices.iter().all(|choice| choice.value != source.id) {
            choices.push(choice(&source.id, source.label));
        }
    }
    if choices.iter().all(|choice| choice.value != saved) {
        let name = saved.split_once(':').map_or(saved, |(_, name)| name);
        choices.push(choice(saved, t.with("source_absent", &[("name", name)])));
    }
    select(id, saved, choices)
}

fn advanced(screen: &Screen, selection: &Selection) -> Section {
    let t = screen.t;
    let encoders = screen.service.native.encoders();
    let mut rows = vec![
        row(
            t.get("format"),
            t.get("format_hint"),
            vec![select(
                "more.format",
                &selection.format,
                [("mkv", "MKV"), ("mp4", "MP4"), ("webm", "WebM")]
                    .map(|(value, label)| choice(value, label.into()))
                    .into(),
            )],
        ),
        row(
            t.get("codec"),
            t.get("codec_hint"),
            vec![select(
                "more.codec",
                &selection.codec,
                codecs(t, selection, encoders.as_ref()),
            )],
        ),
        row(
            t.get("rate_control"),
            String::new(),
            vec![named_select(
                t,
                "more.rate-control",
                "rate",
                &selection.rate_control,
                &["qp", "vbr", "cbr"],
            )],
        ),
    ];
    if selection.rate_control == "cbr" {
        rows.push(row(
            t.get("bitrate"),
            String::new(),
            vec![number(
                BITRATE_FIELD,
                selection.bitrate_kbps,
                BITRATE_KBPS,
                1000,
            )],
        ));
    }
    if let Some(encoders) = encoders {
        rows.push(row(
            t.get("graphics_card"),
            format!("{} · {}", encoders.gpu, encoders.codecs.join(", ")),
            Vec::new(),
        ));
    }
    section(String::new(), rows)
}

pub(super) fn web_codec(codec: &str) -> bool {
    matches!(codec, "auto" | "av1" | "vp9")
}

/// Only what the graphics card confirmed, plus the saved choice when it is no longer possible.
fn codecs(t: &Text, selection: &Selection, encoders: Option<&EncoderSupport>) -> Vec<Choice> {
    let name = |codec: &str| match codec {
        "h264" => "H.264".into(),
        "hevc" => "HEVC (H.265)".into(),
        other => other.to_uppercase(),
    };
    let mut choices = vec![choice("auto", t.get("codec_auto"))];
    choices.extend(
        encoders
            .iter()
            .flat_map(|encoders| &encoders.codecs)
            .filter(|codec| selection.format != "webm" || web_codec(codec))
            .map(|codec| choice(codec, name(codec))),
    );
    if choices.iter().all(|choice| choice.value != selection.codec) {
        let saved = name(&selection.codec);
        choices.push(choice(
            &selection.codec,
            // Without an answer from the card there is nothing to say about the saved codec.
            if encoders.is_some() {
                t.with("codec_unsupported", &[("codec", &saved)])
            } else {
                saved
            },
        ));
    }
    choices
}

fn select(id: &str, value: &str, choices: Vec<Choice>) -> Control {
    Control::Select {
        id: id.into(),
        label: String::new(),
        value: value.into(),
        choices,
        enabled: true,
    }
}

fn named_select(t: &Text, id: &str, prefix: &str, value: &str, values: &[&str]) -> Control {
    let choices = values
        .iter()
        .map(|value| choice(value, t.get(&format!("{prefix}_{value}"))))
        .collect();
    select(id, value, choices)
}

/// Saved when the person leaves the field or presses Enter, not at each digit.
fn number(id: &str, value: u32, range: RangeInclusive<u32>, step: u32) -> Control {
    Control::OptionalNumberField {
        id: id.into(),
        value: Some(value),
        min: *range.start(),
        max: *range.end(),
        step,
        placeholder: String::new(),
    }
}
