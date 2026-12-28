//! The "Customize" screen: two columns of options, each under a part that stays in view.
mod advanced;
mod appearance;
mod basic;
mod metrics;
mod presets;
mod rows;

use crate::{
    Service,
    view::{choice, section, t},
};
use peligames_addon_kit::native_ui::{Control, Section};
use peligames_desktop::{
    DesktopServices,
    monitoring::{self as model, Settings},
};
use rows::{row, segments, switch};

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum EditorTab {
    #[default]
    Basic,
    Advanced,
    Installation,
}

pub(super) fn editor_tabs(tab: EditorTab, in_game: bool, pt: bool) -> Control {
    let mut choices = vec![
        choice("basic", t(pt, "Básico", "Basic")),
        choice("advanced", t(pt, "Avançado", "Advanced")),
    ];
    if !in_game {
        choices.push(choice("installation", t(pt, "Instalação", "Installation")));
    }
    let value = match tab {
        EditorTab::Basic => "basic",
        EditorTab::Advanced => "advanced",
        EditorTab::Installation => "installation",
    };
    segments("editor.mode", value, choices)
}

/// The options of a tab. The preview heads the right column, over what it shows.
struct Columns {
    left: Vec<Control>,
    right: Vec<Control>,
}

impl Service {
    pub(super) fn editor(
        &self,
        desktop: &DesktopServices,
        settings: &Settings,
        installed: bool,
        advanced: bool,
        pt: bool,
    ) -> Result<Section, String> {
        let loaded = desktop
            .monitoring_loaded_preset()?
            .map(|preset| preset.name);
        let saved = desktop.monitoring_presets()?;
        let mut left = presets::controls(&saved, loaded.as_deref(), self.saving_preset, pt);
        let gpus = self.gpus.as_deref().unwrap_or_default();
        let (id, columns) = if advanced {
            left.push(advanced::search(&self.search, pt));
            (
                "editor-advanced",
                advanced::columns(&self.search, settings, gpus, pt),
            )
        } else {
            ("editor-basic", basic::columns(settings, gpus, pt))
        };
        let mut options = activation(settings, pt);
        options.extend(columns.left);
        left.push(list(id.into(), options));

        let mut right = vec![self.preview_card(settings, loaded.as_deref(), installed, pt)];
        if let Some(error) = &self.preview_error {
            right.push(Control::Text {
                label: t(pt, "Falha no teste", "Test failed").into(),
                text: error.clone(),
            });
        }
        right.push(list(format!("{id}-look"), columns.right));
        Ok(section(
            "",
            vec![Control::Split {
                left_percent: 50,
                left,
                right,
            }],
        ))
    }

    fn preview_card(
        &self,
        settings: &Settings,
        loaded: Option<&str>,
        installed: bool,
        pt: bool,
    ) -> Control {
        Control::PositionPreview {
            id: "preview.position".into(),
            hint: t(
                pt,
                "Passe o mouse e clique para posicionar",
                "Hover and click to position",
            )
            .into(),
            positions: model::editor()
                .POSITIONS
                .into_iter()
                .map(|(value, label)| {
                    let label = if pt { label } else { value.replace('-', " ") };
                    choice(value, label)
                })
                .collect(),
            frame: crate::preview::frame(settings, pt),
            actions: vec![Control::Button {
                id: "preview.toggle".into(),
                label: if self.preview_task.is_some() {
                    if self.preview {
                        t(pt, "Fechando teste…", "Closing test…")
                    } else {
                        t(pt, "Abrindo teste…", "Starting test…")
                    }
                } else if self.preview {
                    t(pt, "Fechar teste", "Close test")
                } else {
                    t(pt, "Testar no sistema", "Test on this system")
                }
                .into(),
                enabled: installed && self.preview_task.is_none(),
                danger: false,
                confirmation: None,
            }],
            footer: vec![Control::Button {
                id: "profile.reset-appearance".into(),
                label: t(pt, "Restaurar aparência", "Reset appearance").into(),
                enabled: true,
                danger: false,
                confirmation: loaded.map(|name| {
                    if pt {
                        format!("A aparência guardada em “{name}” também volta ao padrão.")
                    } else {
                        format!("The appearance saved in “{name}” also returns to the default.")
                    }
                }),
            }],
            status: t(pt, "Salvo automaticamente", "Saved automatically").into(),
        }
    }
}

fn list(id: String, items: Vec<Control>) -> Control {
    Control::ScrollList {
        id,
        max_height: 900,
        items,
    }
}

/// Where the monitoring is shown. No preset changes these two.
fn activation(settings: &Settings, pt: bool) -> Vec<Control> {
    vec![
        Control::SettingRow {
            label: t(pt, "Mostrar nos jogos", "Show in games").into(),
            hint: format!(
                "{} {}.",
                t(
                    pt,
                    "Nos jogos abertos pelo PeliGames. Mostre ou oculte com",
                    "In games launched through PeliGames. Show or hide with"
                ),
                model::shortcut_label(&model::text(settings, "toggle_hud"), pt),
            ),
            reorder: None,
            marker: None,
            icon: "mango-pulse".into(),
            controls: vec![switch("launcher_enabled", settings)],
        },
        row(
            t(
                pt,
                "Aplicar também ao MangoHUD do sistema",
                "Apply to the system MangoHUD",
            ),
            t(
                pt,
                "Atualiza a configuração usada fora do launcher e guarda um backup da anterior.",
                "Update the configuration used outside the launcher and keep a backup.",
            ),
            vec![switch("launcher_sync_system", settings)],
        ),
    ]
}
