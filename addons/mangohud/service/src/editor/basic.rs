//! The basic tab: a ready-made style, the metrics, the look, the frame limit and the shortcuts.
use super::{
    Columns, appearance,
    metrics::{gpu_row, metrics},
    rows::{heading, option_row, row, segments},
};
use crate::view::{choice, t};
use peligames_addon_kit::native_ui::{Control, PreviewStyle};
use peligames_desktop::monitoring::{self as model, GpuInfo, Settings};

pub(super) fn columns(settings: &Settings, gpus: &[GpuInfo], pt: bool) -> Columns {
    let mut left = vec![
        heading(
            t(pt, "Escolha um estilo", "Choose a style"),
            t(
                pt,
                "Um ponto de partida pronto. Depois ajuste o que quiser.",
                "Start with a style and adjust it below.",
            ),
            "1",
        ),
        Control::PreviewGrid {
            id: "profile.style".into(),
            styles: styles(settings, pt),
        },
        heading(
            t(pt, "O que mostrar", "What to show"),
            t(
                pt,
                "Escolha as métricas e organize a ordem do painel.",
                "Choose your metrics and arrange the HUD.",
            ),
            "2",
        ),
        gpu_row(gpus, settings, pt),
    ];
    left.extend(metrics(settings, pt));
    let mut right = appearance::controls(settings, pt);
    right.extend(frame_limit(settings, pt));
    right.extend(shortcuts(settings, pt));
    Columns { left, right }
}

fn styles(settings: &Settings, pt: bool) -> Vec<PreviewStyle> {
    let specs = model::specs();
    model::editor()
        .PRESETS
        .into_iter()
        .map(|builtin| {
            let style = model::apply_preset(&builtin.id, settings);
            let selected = model::text(settings, "launcher_hud_custom_order").is_empty()
                && ["position", "launcher_hud_order", "fps_metrics"]
                    .iter()
                    .all(|key| style.get(*key) == settings.get(*key))
                && specs
                    .iter()
                    .filter(|spec| spec.kind == "toggle")
                    .all(|spec| style[&spec.key] == settings[&spec.key]);
            let (label, description) = if pt {
                (builtin.name, builtin.description)
            } else {
                match builtin.id.as_str() {
                    "basic" => ("Essential".into(), "FPS, CPU, GPU and memory.".into()),
                    "full" => ("Detailed".into(), "Sensors, clocks and graph.".into()),
                    "horizontal" => ("Strip".into(), "Everything on one line.".into()),
                    _ => ("FPS only".into(), "Title and frame rate.".into()),
                }
            };
            PreviewStyle {
                value: builtin.id,
                label,
                description,
                selected,
                frame: crate::preview::frame(&style, pt),
            }
        })
        .collect()
}

fn frame_limit(settings: &Settings, pt: bool) -> Vec<Control> {
    let presets = model::editor().LIMITS;
    let limit = model::number(settings, "fps_limit") as u32;
    let custom = !presets.iter().any(|(value, _)| *value == limit);
    let mut limits = presets
        .into_iter()
        .map(|(n, label)| {
            choice(
                n.to_string(),
                if n == 0 {
                    t(pt, "Sem limite", "Unlimited").into()
                } else {
                    label
                },
            )
        })
        .collect::<Vec<_>>();
    limits.push(choice("other", t(pt, "Outro", "Custom")));
    let current_limit = if !model::text(settings, "launcher_fps_limits").is_empty() {
        String::new()
    } else if custom {
        "other".into()
    } else {
        limit.to_string()
    };
    let mut limit_controls = vec![segments("profile.fps-limit", current_limit, limits)];
    if custom {
        limit_controls.push(Control::NumberField {
            id: "field.fps_limit".into(),
            value: f64::from(limit),
            min: 1.,
            max: 1000.,
            step: 1.,
        });
    }
    vec![
        heading(
            t(pt, "Limitar FPS", "Frame rate limit"),
            t(
                pt,
                "Menos FPS reduz o calor, o ruído e o consumo de bateria.",
                "A lower frame rate reduces heat, noise and battery use.",
            ),
            "ϟ",
        ),
        Control::Inline {
            controls: limit_controls,
        },
        row(
            t(
                pt,
                "Alternar limites durante o jogo",
                "Cycle limits in game",
            ),
            t(
                pt,
                "Use 0 para sem limite. A lista substitui o limite único.",
                "Use 0 for unlimited. The list replaces the single limit.",
            ),
            vec![Control::PlainField {
                id: "field.launcher_fps_limits".into(),
                value: model::text(settings, "launcher_fps_limits").into(),
                placeholder: t(pt, "Ex.: 30,60,120,0", "E.g. 30,60,120,0").into(),
            }],
        ),
        segments(
            "profile.fps-cycle",
            model::text(settings, "launcher_fps_limits"),
            [
                choice("30,60,120", "30 → 60 → 120"),
                choice("60,120,144", "60 → 120 → 144"),
                choice(
                    "30,60,0",
                    t(pt, "30 → 60 → Sem limite", "30 → 60 → Unlimited"),
                ),
            ],
        ),
        option_row(settings, "toggle_fps_limit", pt),
        Control::Text {
            label: String::new(),
            text: t(
                pt,
                "O limite configurado nas opções de um jogo tem prioridade.",
                "A limit set in a game's options takes priority.",
            )
            .into(),
        },
    ]
}

fn shortcuts(settings: &Settings, pt: bool) -> Vec<Control> {
    vec![
        heading(
            t(pt, "Atalhos no jogo", "In-game shortcuts"),
            t(
                pt,
                "Clique no atalho e pressione a combinação desejada. Esc cancela a captura.",
                "Click a shortcut and press the desired combination. Esc cancels recording.",
            ),
            "",
        ),
        option_row(settings, "toggle_hud", pt),
        option_row(settings, "toggle_logging", pt),
        option_row(settings, "reset_fps_metrics", pt),
    ]
}
