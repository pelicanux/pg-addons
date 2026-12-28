//! "Avançado": fine tuning, out of the way of who only wants to turn MAKO on.
use super::{
    category, dll_picker, fields,
    game::{single_model, Game},
    game_view::{note, option, options},
    row, section, switch, Text,
};
use peligames_addon_kit::native_ui::{Category, Choice, Control, RangeUnit, Section, StatusTone};
use peligames_mako::{settings::requires_dll, Settings};

const STEP: f64 = 0.05;

pub(super) fn frame(t: Text) -> Category {
    category(
        "advanced",
        t.get("advanced"),
        "sliders",
        t.get("advanced.hint"),
    )
}

/// With the game open, only what changes right away is shown.
pub(super) fn tab(t: Text, game: &Game) -> Category {
    let mut tab = frame(t);
    let settings = game.settings();
    tab.sections = vec![frames(t, settings), performance(t, game, settings)];
    if game.running {
        tab.sections
            .insert(0, section("", vec![note(t.get("advanced.running"))]));
    } else {
        tab.sections.push(image(t, game, settings));
    }
    tab
}

fn frames(t: Text, settings: &Settings) -> Section {
    let mut controls = vec![row(
        t.get("adaptive"),
        t.get("adaptive.hint"),
        switch(fields::ADAPTIVE, settings.adaptive, true),
    )];
    if settings.adaptive {
        controls.push(row(
            t.get("target"),
            t.get("target.hint"),
            number(fields::TARGET, settings.target_fps, fields::TARGET_RANGE),
        ));
    }
    controls.extend([
        row(
            t.get("generate"),
            t.get("generate.hint"),
            switch(fields::GENERATE, settings.live_enabled, true),
        ),
        row(
            t.get("cap"),
            t.get("cap.hint"),
            number(fields::CAP, settings.base_fps_cap, fields::LIMIT_RANGE),
        ),
        row(
            t.get("threshold"),
            t.get("threshold.hint"),
            number(
                fields::THRESHOLD,
                settings.refresh_threshold,
                fields::LIMIT_RANGE,
            ),
        ),
    ]);
    section(t.get("section.frames"), controls)
}

fn performance(t: Text, game: &Game, settings: &Settings) -> Section {
    let mut controls = vec![
        row(
            t.get("flow"),
            t.get("flow.hint"),
            range(
                fields::FLOW,
                settings.flow_scale,
                fields::FLOW_RANGE,
                RangeUnit::Percent,
            ),
        ),
        row(
            t.get("performance"),
            t.get("performance.hint"),
            switch(fields::PERFORMANCE, settings.performance, true),
        ),
    ];
    if !game.running {
        controls.extend([
            row(
                t.get("ultra"),
                t.get("next_launch"),
                switch(fields::ULTRA, settings.ultra_performance, true),
            ),
            row(
                t.get("fp16"),
                t.get("next_launch"),
                switch(fields::FP16, settings.allow_fp16, true),
            ),
        ]);
        controls.extend(device(t, game, settings));
    }
    section(t.get("section.performance"), controls)
}

/// There is only a choice with a second device, or to leave one that was saved before.
fn device(t: Text, game: &Game, settings: &Settings) -> Option<Control> {
    let devices = &game.launch.graphics_devices;
    if devices.len() < 2 && settings.gpu.is_empty() {
        return None;
    }
    let mut choices = vec![choice("", t.get("gpu.same"))];
    for device in devices
        .iter()
        .filter(|device| !device.pci_address.is_empty())
    {
        let twins = devices.iter().filter(|other| other.name == device.name);
        let label = if twins.count() > 1 {
            format!("{} · {}", device.name, device.pci_address)
        } else {
            device.name.clone()
        };
        choices.push(choice(&device.pci_address, &label));
    }
    let gpu = &settings.gpu;
    Some(row(
        t.get("gpu"),
        t.get("next_launch"),
        select(fields::GPU, gpu, choices),
    ))
}

fn image(t: Text, game: &Game, settings: &Settings) -> Section {
    let needs_dll = requires_dll(settings);
    let mut controls = Vec::new();
    if game.draft.pending.is_some() {
        controls.push(waiting(t));
    }
    controls.push(row(
        t.get("scaling"),
        t.get("scaling.hint"),
        switch(fields::SCALING, settings.scaling_enabled, true),
    ));
    if settings.scaling_enabled {
        controls.extend(scaling(t, settings));
    }
    if !single_model(settings) {
        controls.push(row(
            t.get("model"),
            t.get("next_launch"),
            options(
                fields::MODEL,
                &settings.frame_generation_model,
                vec![
                    option("mako-fg", "MAKO FG", t.get("model.mako.hint")),
                    option(
                        "lossless-scaling",
                        "Lossless Scaling",
                        t.get("model.lossless.hint"),
                    ),
                ],
            ),
        ));
    }
    if needs_dll || !settings.dll.is_empty() {
        let hint = if settings.dll.is_empty() {
            t.get("dll.hint")
        } else {
            &settings.dll
        };
        controls.push(row("Lossless.dll", hint, dll_picker(t, fields::DLL)));
    }
    controls.extend(version(t, game, settings));
    section(t.get("section.image"), controls)
}

/// Why the choice on screen is not saved yet.
fn waiting(t: Text) -> Control {
    Control::StatusCard {
        icon: "menu-document".into(),
        tone: StatusTone::Accent,
        title: t.get("dll.waiting").into(),
        subtitle: t.get("dll.waiting.hint").into(),
        body: Vec::new(),
        actions: Vec::new(),
    }
}

fn scaling(t: Text, settings: &Settings) -> [Control; 3] {
    let methods = [
        ("native", t.get("method.native")),
        ("mako", "MAKO Scaler"),
        ("ls1", "LS1"),
        ("ls1-performance", t.get("method.ls1_performance")),
    ]
    .map(|(value, label)| option(value, label, ""));
    [
        row(
            t.get("method"),
            t.get("next_launch"),
            options(fields::METHOD, &settings.scaling_method, methods.into()),
        ),
        row(
            t.get("factor"),
            t.get("next_launch"),
            range(
                fields::FACTOR,
                settings.scaling_factor,
                fields::FACTOR_RANGE,
                RangeUnit::Number,
            ),
        ),
        row(
            t.get("sharpness"),
            t.get("next_launch"),
            range(
                fields::SHARPNESS,
                settings.scaling_sharpness,
                fields::SHARPNESS_RANGE,
                RangeUnit::Percent,
            ),
        ),
    ]
}

/// There is only a choice with a second version, or for a game that uses one that is gone.
fn version(t: Text, game: &Game, settings: &Settings) -> Option<Control> {
    let mut versions: Vec<_> = game
        .versions
        .iter()
        .map(|own| own.version.as_str())
        .collect();
    let used = settings.runtime_version.as_str();
    if !versions.contains(&used) && !versions.is_empty() {
        versions.push(used);
    }
    (versions.len() > 1).then(|| {
        let choices = versions.into_iter().map(|own| choice(own, own)).collect();
        row(
            t.get("version"),
            t.get("version.hint"),
            select(fields::VERSION, used, choices),
        )
    })
}

fn choice(value: &str, label: &str) -> Choice {
    Choice {
        value: value.into(),
        label: label.into(),
    }
}

/// Keeps what is saved selectable even when the host no longer offers it.
fn select(id: &str, value: &str, mut choices: Vec<Choice>) -> Control {
    if !choices.iter().any(|choice| choice.value == value) {
        choices.push(choice(value, value));
    }
    Control::Select {
        id: id.into(),
        label: String::new(),
        value: value.into(),
        choices,
        enabled: true,
    }
}

/// Saved when the person leaves the field, not at each digit. Zero shows as an empty field.
fn number(id: &str, value: u16, (min, max): (u16, u16)) -> Control {
    Control::OptionalNumberField {
        id: id.into(),
        value: (value > 0).then_some(value.into()),
        min: min.into(),
        max: max.into(),
        step: 1,
        placeholder: min.to_string(),
    }
}

fn range(id: &str, value: f32, (min, max): (f32, f32), unit: RangeUnit) -> Control {
    // The exact decimals of the setting, without the noise of a wider float.
    let exact = |number: f32| f64::from((number * 100.).round()) / 100.;
    Control::Range {
        id: id.into(),
        value: exact(value).clamp(exact(min), exact(max)),
        min: exact(min),
        max: exact(max),
        step: STEP,
        unit,
        preview: None,
    }
}
