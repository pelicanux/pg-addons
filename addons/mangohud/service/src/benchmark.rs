//! Game-scoped benchmark selection and comparison data for the native host.
use crate::view::{choice, section, select, t};
use peligames_addon_kit::native_ui::{
    Comparison, ComparisonMetric, Context, Control, Section, StatusTone,
};
use peligames_desktop::{
    DesktopServices,
    monitoring::{self, BenchmarkFile, BenchmarkStats},
};
use std::path::Path;

const SIDES: [&str; 2] = ["first", "second"];
const COLORS: [u32; 2] = [0x64b5f6, 0xfb923c];

#[derive(Default)]
pub(crate) struct Benchmarks {
    files: Option<Vec<BenchmarkFile>>,
    selected: [Option<Recording>; 2],
    labels: [String; 2],
    detailed: bool,
    error: Option<String>,
}

struct Recording {
    name: String,
    manual: bool,
    stats: BenchmarkStats,
}

impl Benchmarks {
    fn list(desktop: &DesktopServices, context: &Context) -> Result<Vec<BenchmarkFile>, String> {
        desktop.list_benchmarks(
            context.game_name.as_deref(),
            context.executable.as_deref().and_then(Path::to_str),
            context.directory.as_deref().and_then(Path::to_str),
        )
    }

    fn listed_recording(
        desktop: &DesktopServices,
        context: &Context,
        name: &str,
    ) -> Result<Recording, String> {
        let csv = desktop.read_benchmark(name, context.game_name.as_deref())?;
        Ok(Recording {
            name: name.into(),
            manual: false,
            stats: monitoring::parse_benchmark(&csv)?,
        })
    }

    pub(crate) fn initialize(&mut self, desktop: &DesktopServices, context: &Context) {
        if self.files.is_none() {
            if let Err(error) = self.refresh(desktop, context, true) {
                self.error = Some(error);
            }
        }
    }

    fn refresh(
        &mut self,
        desktop: &DesktopServices,
        context: &Context,
        latest: bool,
    ) -> Result<(), String> {
        let files = Self::list(desktop, context)?;
        self.error = None;
        if latest {
            let mut selected = [None, None];
            for (index, entry) in [files.get(1), files.first()].into_iter().enumerate() {
                if let Some(entry) = entry {
                    match Self::listed_recording(desktop, context, &entry.name) {
                        Ok(recording) => selected[index] = Some(recording),
                        Err(error) => self.error = Some(format!("{} · {error}", entry.name)),
                    }
                }
            }
            self.selected = selected;
        } else {
            for selected in &mut self.selected {
                if let Some(recording) = selected.as_ref().filter(|r| !r.manual) {
                    if files.iter().any(|f| f.name == recording.name) {
                        *selected =
                            Some(Self::listed_recording(desktop, context, &recording.name)?);
                    } else {
                        *selected = None;
                    }
                }
            }
        }
        self.files = Some(files);
        Ok(())
    }

    pub(crate) fn action(
        &mut self,
        desktop: &DesktopServices,
        context: &Context,
        action: &str,
        value: &str,
    ) -> Result<(), String> {
        match action {
            "benchmark.latest" => return self.refresh(desktop, context, true),
            "benchmark.refresh" => return self.refresh(desktop, context, false),
            "benchmark.mode" => {
                self.detailed = match value {
                    "simple" => false,
                    "detailed" => true,
                    _ => return Err("Modo de comparação inválido.".into()),
                };
                return Ok(());
            }
            _ => {}
        }
        let (kind, side) = action
            .rsplit_once('.')
            .ok_or("Ação de comparação inválida.")?;
        let index = SIDES
            .iter()
            .position(|item| *item == side)
            .ok_or("Teste inválido.")?;
        match kind {
            "benchmark.name" => {
                self.labels[index] = value.chars().take(48).collect();
            }
            "benchmark.record" => {
                if value == "@manual" && self.selected[index].as_ref().is_some_and(|r| r.manual) {
                    return Ok(());
                }
                self.selected[index] = if value.is_empty() {
                    None
                } else {
                    let files = self.files.as_deref().unwrap_or_default();
                    if !files.iter().any(|file| file.name == value)
                        || self.selected[1 - index]
                            .as_ref()
                            .is_some_and(|r| !r.manual && r.name == value)
                    {
                        return Err("Escolha um registro diferente para cada teste.".into());
                    }
                    Some(Self::listed_recording(desktop, context, value)?)
                };
            }
            "benchmark.import" => {
                let path = Path::new(value);
                if !path
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("csv"))
                {
                    return Err("Selecione um registro CSV.".into());
                }
                let (file, stats) = desktop.select_manual_benchmark(path)?;
                self.selected[index] = Some(Recording {
                    name: file.name,
                    manual: true,
                    stats,
                });
            }
            _ => return Err("Ação de comparação inválida.".into()),
        }
        Ok(())
    }

    pub(crate) fn view(&self, title: &str, shortcut: &str, pt: bool) -> Section {
        let files = self.files.as_deref().unwrap_or_default();
        let title = format!(
            "{} — {title}",
            t(pt, "Comparar benchmarks", "Compare benchmarks")
        );
        let mode = Box::new(Control::Segmented {
            id: "benchmark.mode".into(),
            value: if self.detailed { "detailed" } else { "simple" }.into(),
            choices: vec![
                choice("simple", t(pt, "Simples", "Simple")),
                choice("detailed", t(pt, "Detalhado", "Detailed")),
            ],
        });
        let hint = format!(
            "{} {shortcut} {}",
            t(pt, "No jogo, use", "In game, use"),
            t(
                pt,
                "para iniciar e encerrar cada gravação. Repita o mesmo trecho com os mesmos gráficos e resolução.",
                "to start and stop each recording. Repeat the same scene with the same graphics settings and resolution."
            ),
        );
        let actions = vec![
            super::view::button(
                "benchmark.latest",
                t(
                    pt,
                    "Comparar os dois últimos testes",
                    "Compare the latest two tests",
                ),
            ),
            super::view::button(
                "benchmark.refresh",
                t(pt, "Atualizar registros", "Refresh recordings"),
            ),
        ];
        let notice = if let Some(error) = &self.error {
            error.clone()
        } else if files.is_empty() && self.selected.iter().all(Option::is_none) {
            t(
                pt,
                "Nenhum benchmark encontrado. Grave um teste ou abra um CSV manualmente.",
                "No benchmarks found. Record a test or open a CSV manually.",
            )
            .into()
        } else if files.len() == 1 && self.selected.iter().filter(|v| v.is_some()).count() < 2 {
            t(
                pt,
                "Só há um registro deste jogo. Grave ou importe outro para comparar.",
                "There is one recording for this game. Record or import another to compare.",
            )
            .into()
        } else {
            String::new()
        };
        let labels = std::array::from_fn(|index| {
            if self.labels[index].trim().is_empty() && !pt {
                format!("Test {}", ['A', 'B'][index])
            } else {
                monitoring::test_label(&self.labels[index], index)
            }
        });
        let picker = |index: usize| {
            let side = SIDES[index];
            let mut options = vec![choice(
                "",
                t(pt, "Selecione um registro", "Select a recording"),
            )];
            if let Some(manual) = self.selected[index].as_ref().filter(|r| r.manual) {
                options.push(choice(
                    "@manual",
                    format!("{} ({})", manual.name, t(pt, "manual", "manual")),
                ));
            }
            let other = self.selected[1 - index].as_ref().filter(|r| !r.manual);
            options.extend(
                files
                    .iter()
                    .filter(|file| other.is_none_or(|r| r.name != file.name))
                    .map(|file| choice(&file.name, &file.name)),
            );
            let selected = self.selected[index]
                .as_ref()
                .map_or("", |r| if r.manual { "@manual" } else { &r.name });
            vec![
                Control::SettingRow {
                    label: [
                        t(pt, "A · Referência", "A · Reference"),
                        t(pt, "B · Comparação", "B · Comparison"),
                    ][index]
                        .into(),
                    hint: String::new(),
                    reorder: None,
                    marker: Some(COLORS[index]),
                    icon: String::new(),
                    controls: vec![],
                },
                Control::PlainField {
                    id: format!("benchmark.name.{side}"),
                    value: self.labels[index].clone(),
                    placeholder: labels[index].clone(),
                },
                note(t(pt, "Registro do teste", "Test recording").into()),
                Control::Inline {
                    controls: vec![
                        select(format!("benchmark.record.{side}"), "", selected, options),
                        Control::FilePicker {
                            id: format!("benchmark.import.{side}"),
                            label: t(pt, "Abrir CSV", "Open CSV").into(),
                            hint: String::new(),
                            extensions: vec!["csv".into()],
                            directory: false,
                            enabled: true,
                        },
                    ],
                },
            ]
        };
        let pickers = [picker(0), picker(1)];
        let has_results = self.selected.iter().any(Option::is_some) || !files.is_empty();
        let recordings = std::array::from_fn(|index| {
            self.selected[index]
                .as_ref()
                .map(|r| r.name.clone())
                .unwrap_or_default()
        });
        let samples = std::array::from_fn(|index| {
            self.selected[index]
                .as_ref()
                .map(|r| {
                    r.stats
                        .graph
                        .iter()
                        .copied()
                        .filter(|v| v.is_finite() && *v >= 0.)
                        .collect()
                })
                .unwrap_or_default()
        });
        let mut controls = vec![Control::Comparison(Comparison {
            title,
            mode,
            hint,
            notice,
            actions,
            pickers,
            labels,
            recordings,
            metrics: if has_results {
                self.metrics(pt)
            } else {
                Vec::new()
            },
            samples,
            detailed: self.detailed,
            export: self.selected.iter().all(Option::is_some),
        })];
        if has_results {
            controls.push(note(t(pt, "Mínimos estimados pelas amostras gravadas. A RAM corresponde ao uso do sistema. Os nomes dos testes são rótulos e não renomeiam os CSVs.", "Low FPS values are estimated from recorded samples. RAM is system usage. Test labels do not rename CSV files.").into()));
        }
        section("", controls)
    }

    fn metrics(&self, pt: bool) -> Vec<ComparisonMetric> {
        type ReadMetric = fn(&BenchmarkStats) -> Option<f64>;
        let stats = &self.selected;
        let group_fps = t(pt, "Fluidez", "Frame pacing");
        let group_use = t(pt, "Uso de hardware", "Hardware usage");
        let group_record = t(pt, "Sobre as gravações", "About the recordings");
        let rows: [(&str, &str, &str, &str, bool, ReadMetric); 12] = [
            (
                "average_fps",
                t(pt, "FPS médio", "Average FPS"),
                group_fps,
                "FPS",
                true,
                |s| Some(s.average_fps),
            ),
            (
                "low_1",
                t(pt, "1% Low (amostras)", "1% Low (samples)"),
                group_fps,
                "FPS",
                true,
                |s| Some(s.low_1),
            ),
            (
                "low_01",
                t(pt, "0.1% Low (amostras)", "0.1% Low (samples)"),
                group_fps,
                "FPS",
                false,
                |s| Some(s.low_01),
            ),
            (
                "frame_time",
                t(pt, "Frametime médio", "Average frame time"),
                group_fps,
                "ms",
                true,
                |s| Some(s.frame_time),
            ),
            (
                "cpu_load",
                t(pt, "Uso médio da CPU", "Average CPU usage"),
                group_use,
                "%",
                false,
                |s| s.cpu_load,
            ),
            (
                "gpu_load",
                t(pt, "Uso médio da GPU", "Average GPU usage"),
                group_use,
                "%",
                false,
                |s| s.gpu_load,
            ),
            (
                "ram",
                t(pt, "RAM média em uso (sistema)", "Average system RAM usage"),
                group_use,
                "GiB",
                false,
                |s| s.ram_used,
            ),
            (
                "vram",
                t(pt, "VRAM média em uso", "Average VRAM usage"),
                group_use,
                "GiB",
                false,
                |s| s.vram_used,
            ),
            (
                "power",
                t(pt, "Consumo médio da GPU", "Average GPU power"),
                group_use,
                "W",
                false,
                |s| s.gpu_power,
            ),
            (
                "temp",
                t(pt, "Temperatura média da GPU", "Average GPU temperature"),
                group_use,
                "°C",
                false,
                |s| s.gpu_temp,
            ),
            (
                "duration",
                t(pt, "Duração registrada", "Recording duration"),
                group_record,
                "s",
                false,
                |s| s.duration,
            ),
            (
                "samples",
                t(pt, "Amostras", "Samples"),
                group_record,
                "",
                false,
                |s| Some(s.samples as f64),
            ),
        ];
        rows.into_iter()
            .map(|(id, label, group, unit, summary, read)| {
                let values = std::array::from_fn(|index| {
                    stats[index]
                        .as_ref()
                        .and_then(|r| read(&r.stats))
                        .filter(|v| v.is_finite() && *v >= 0.)
                });
                let insight = monitoring::comparison_insight(
                    id,
                    unit,
                    id == "frame_time",
                    values[0],
                    values[1],
                );
                let difference = if pt {
                    insight.text
                } else {
                    match values {
                        [Some(a), Some(b)] => format!(
                            "{:+.1} {} in B",
                            b - a,
                            if unit == "%" { "p.p." } else { unit }
                        ),
                        _ => "No data to compare".into(),
                    }
                };
                ComparisonMetric {
                    label: label.into(),
                    group: group.into(),
                    description: description(id, pt).into(),
                    unit: unit.into(),
                    values,
                    summary,
                    difference,
                    tone: match insight.tone {
                        monitoring::InsightTone::Positive => StatusTone::Success,
                        monitoring::InsightTone::Negative => StatusTone::Danger,
                        monitoring::InsightTone::Neutral => StatusTone::Muted,
                    },
                }
            })
            .collect()
    }
}

fn note(text: String) -> Control {
    Control::Text {
        label: String::new(),
        text,
    }
}

fn description(id: &str, pt: bool) -> &'static str {
    match id {
        "average_fps" => t(
            pt,
            "Ritmo médio de exibição dos quadros.",
            "Average rate at which frames are displayed.",
        ),
        "low_1" => t(
            pt,
            "Estimativa de FPS para os 1% piores tempos.",
            "Estimated FPS for the slowest 1% of samples.",
        ),
        "low_01" => t(
            pt,
            "Estimativa de FPS para os 0,1% piores tempos.",
            "Estimated FPS for the slowest 0.1% of samples.",
        ),
        "frame_time" => t(
            pt,
            "Tempo médio entre quadros. Menor é melhor.",
            "Average time between frames. Lower is better.",
        ),
        "cpu_load" => t(
            pt,
            "Ocupação média do processador.",
            "Average processor utilization.",
        ),
        "gpu_load" => t(
            pt,
            "Ocupação média da placa de vídeo.",
            "Average graphics card utilization.",
        ),
        "ram" => t(
            pt,
            "Memória em uso no sistema.",
            "Memory in use across the system.",
        ),
        "vram" => t(pt, "Memória de vídeo em uso.", "Video memory in use."),
        "power" => t(
            pt,
            "Potência média durante a gravação.",
            "Average power during recording.",
        ),
        "temp" => t(
            pt,
            "Temperatura média durante a gravação.",
            "Average temperature during recording.",
        ),
        "duration" => t(
            pt,
            "Prefira gravações de duração semelhante.",
            "Prefer recordings of similar duration.",
        ),
        "samples" => t(
            pt,
            "Número de leituras válidas.",
            "Number of valid measurements.",
        ),
        _ => "",
    }
}
