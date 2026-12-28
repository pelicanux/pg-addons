//! How the HUD looks: layout, order, sizes and colors.
use super::rows::{heading, option_row, range_row, row, segments};
use crate::view::{choice, t};
use peligames_addon_kit::native_ui::{Control, PaletteChoice, RangePreview, RangeUnit};
use peligames_desktop::monitoring::{self as model, Settings};

pub(super) fn controls(settings: &Settings, pt: bool) -> Vec<Control> {
    let mut controls = vec![
        heading(
            t(pt, "Aparência", "Appearance"),
            t(
                pt,
                "Para mudar a posição, clique no lugar desejado na prévia.",
                "Click a position on the preview to move the HUD.",
            ),
            "3",
        ),
        row(
            t(pt, "Formato", "Layout"),
            "",
            vec![segments(
                "profile.layout",
                if model::enabled(settings, "horizontal") {
                    "horizontal"
                } else if model::enabled(settings, "hud_compact") {
                    "compact"
                } else {
                    "vertical"
                },
                [
                    choice("vertical", t(pt, "Coluna", "Column")),
                    choice("horizontal", t(pt, "Linha", "Row")),
                    choice("compact", t(pt, "Compacto", "Compact")),
                ],
            )],
        ),
        row(
            t(pt, "Ordem das informações", "Information order"),
            t(
                pt,
                "Hardware antes ou depois do FPS",
                "Hardware before or after FPS",
            ),
            vec![segments(
                "profile.order",
                model::text(settings, "launcher_hud_order"),
                [
                    choice("fps-first", t(pt, "FPS primeiro", "FPS first")),
                    choice(
                        "hardware-first",
                        t(pt, "Hardware primeiro", "Hardware first"),
                    ),
                ],
            )],
        ),
        range_row(
            settings,
            "font_size",
            t(pt, "Tamanho do texto", "Text size"),
            "",
            (14., 40., 1.),
            RangeUnit::Pixels,
            RangePreview::Font,
        ),
        range_row(
            settings,
            "background_alpha",
            t(pt, "Fundo", "Background"),
            t(
                pt,
                "Quanto o painel esconde o jogo",
                "How much of the game the panel covers",
            ),
            (0., 1., 0.05),
            RangeUnit::Percent,
            RangePreview::BackgroundOpacity,
        ),
        range_row(
            settings,
            "round_corners",
            t(pt, "Cantos arredondados", "Rounded corners"),
            "",
            (0., 20., 1.),
            RangeUnit::Number,
            RangePreview::Corners,
        ),
        row(
            t(pt, "Cores", "Colors"),
            "",
            vec![Control::PaletteChoices {
                id: "profile.palette".into(),
                choices: palettes(settings),
            }],
        ),
    ];
    for (key, label, hint) in [
        (
            "gpu_load_change",
            t(pt, "Cor pelo uso da GPU", "Color by GPU load"),
            t(
                pt,
                "Muda a cor do percentual conforme a carga",
                "Color the percentage according to load",
            ),
        ),
        (
            "gpu_load_value",
            t(pt, "Faixas de uso da GPU", "GPU load thresholds"),
            t(
                pt,
                "Limites de carga média e alta",
                "Medium and high load thresholds",
            ),
        ),
        (
            "gpu_load_color",
            t(pt, "Cores por uso da GPU", "GPU load colors"),
            t(pt, "Carga baixa, média e alta", "Low, medium and high load"),
        ),
        (
            "text_outline",
            t(pt, "Contorno no texto", "Text outline"),
            t(
                pt,
                "Ajuda a ler em cenas claras",
                "Improves readability in bright scenes",
            ),
        ),
    ] {
        let mut item = option_row(settings, key, pt);
        if let Control::SettingRow {
            label: title,
            hint: help,
            controls: fields,
            ..
        } = &mut item
        {
            *title = label.into();
            *help = hint.into();
            if let Some(Control::Select { enabled, .. }) = fields.first_mut() {
                *enabled = model::enabled(settings, "gpu_load_change");
            }
        }
        controls.push(item);
    }
    controls
}

fn palettes(settings: &Settings) -> Vec<PaletteChoice> {
    model::editor()
        .PALETTES
        .into_iter()
        .map(|palette| {
            let selected = ["text_color", "gpu_color", "cpu_color"]
                .into_iter()
                .zip(&palette.colors)
                .all(|(key, value)| model::text(settings, key).eq_ignore_ascii_case(value));
            PaletteChoice {
                name: palette.name,
                selected,
                colors: palette
                    .colors
                    .iter()
                    .skip(1)
                    .filter_map(|color| u32::from_str_radix(color, 16).ok())
                    .collect(),
            }
        })
        .collect()
}
