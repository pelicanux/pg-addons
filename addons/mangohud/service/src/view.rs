use crate::{
    Service,
    editor::{EditorTab, editor_tabs},
    game,
};
use peligames_addon_kit::native_ui::{
    Category, Choice, Context, Control, Section, View,
};
use peligames_desktop::{
    DesktopServices, monitoring,
};

pub(super) fn t<'a>(pt: bool, portuguese: &'a str, english: &'a str) -> &'a str {
    if pt { portuguese } else { english }
}
pub(super) fn choice(value: impl Into<String>, label: impl Into<String>) -> Choice {
    Choice {
        value: value.into(),
        label: label.into(),
    }
}
pub(super) fn select(
    id: impl Into<String>,
    label: impl Into<String>,
    value: impl Into<String>,
    choices: Vec<Choice>,
) -> Control {
    Control::Select {
        id: id.into(),
        label: label.into(),
        value: value.into(),
        choices,
        enabled: true,
    }
}
pub(super) fn section(title: impl Into<String>, controls: Vec<Control>) -> Section {
    Section {
        title: title.into(),
        controls,
        columns: false,
    }
}
fn category(id: &str, label: &str, icon: &str, sections: Vec<Section>) -> Category {
    Category {
        id: id.into(),
        label: label.into(),
        icon: icon.into(),
        hint: String::new(),
        enabled: true,
        hide_header: false,
        sections,
    }
}
pub(super) fn button(id: &str, label: &str) -> Control {
    Control::Button {
        id: id.into(),
        label: label.into(),
        enabled: true,
        danger: false,
        confirmation: None,
    }
}
fn text(label: &str, text: impl Into<String>) -> Control {
    Control::Text {
        label: label.into(),
        text: text.into(),
    }
}

fn installation_section(executable: Option<String>, installed: bool, pt: bool) -> Section {
    let mut controls = vec![text(
        t(pt, "Componente do sistema", "System component"),
        executable.unwrap_or_else(|| t(pt,
            "O MangoHud não foi detectado. Instale o componente para usar o monitoramento nos jogos. O sistema solicitará autorização administrativa.",
            "MangoHud was not detected. Install the component to monitor games. The system will ask for administrator authorization."
        ).into()),
    )];
    controls.push(button(
        "component.check",
        t(pt, "Verificar instalação", "Check installation"),
    ));
    if !installed {
        controls.push(Control::Button {
            id: "component.install".into(),
            label: t(pt, "Instalar MangoHud no sistema", "Install MangoHud on this system").into(),
            enabled: true,
            danger: false,
            confirmation: Some(t(pt,
                "O PeliGames vai baixar o pacote oficial do MangoHud, verificar sua integridade e solicitar autorização do sistema para instalá-lo.",
                "PeliGames will download the official MangoHud package, check its integrity and ask the system for authorization to install it."
            ).into()),
        });
    }
    section("MangoHud", controls)
}

impl Service {
    pub(super) fn view(
        &self,
        desktop: &DesktopServices,
        context: &Context,
    ) -> Result<View, String> {
        let pt = context.language.starts_with("pt");
        let status = desktop.monitoring_status();
        let title = t(pt, "Monitoramento", "Monitoring");
        let in_game = context.game_id.is_some();
        let tab = if in_game { self.game_tab } else { self.hub_tab };
        let mut content = if tab == EditorTab::Installation {
            let mut section = installation_section(status.executable.clone(), status.installed, pt);
            section.title.clear();
            section.controls.insert(
                0,
                Control::SettingsHeading {
                    title: t(
                        pt,
                        "Prepare o MangoHud no seu sistema",
                        "Set up MangoHud on your system",
                    )
                    .into(),
                    hint: t(
                        pt,
                        "Verifique a instalação para usar o monitoramento nos jogos.",
                        "Check the installation to use monitoring in games.",
                    )
                    .into(),
                    badge: String::new(),
                    accent: false,
                },
            );
            section
        } else {
            let settings = desktop.monitoring_profile()?.settings;
            self.editor(
                desktop,
                &settings,
                status.installed,
                tab == EditorTab::Advanced,
                pt,
            )?
        };
        if !in_game && tab == EditorTab::Installation {
            content.controls.push(Control::Row {
                label: t(pt, "Redefinir", "Reset").into(),
                text: t(pt, "Restaura o perfil global do MangoHUD. Presets salvos e registros são preservados.",
                    "Restores the global MangoHUD profile. Keeps saved presets and logs.").into(),
                controls: vec![Control::Button {
                    id: "profile.reset".into(),
                    label: t(pt, "Redefinir perfil global", "Reset global profile").into(),
                    enabled: true,
                    danger: true,
                    confirmation: Some(t(pt, "Restaurar o perfil global do MangoHUD?", "Restore the default global MangoHUD profile?").into()),
                }],
            });
        }
        content.controls.insert(0, editor_tabs(tab, in_game, pt));
        let mut editor = category(
            "monitoring",
            t(pt, "Personalizar", "Customize"),
            "mango-pulse",
            vec![content],
        );
        editor.hide_header = true;

        let refresh_ms = self.preview_task.as_ref().map(|_| 400);
        if !in_game {
            return Ok(View {
                title: title.into(),
                categories: vec![editor],
                refresh_ms,
                ..View::default()
            });
        }

        let mut game = category(
            "game",
            t(pt, "Neste jogo", "This game"),
            "settings",
            vec![section("", game::controls(desktop, context, status.installed)?)],
        );
        game.hide_header = true;
        let mut categories = vec![game];
        let install = category(
            "installation",
            t(pt, "Instalação", "Installation"),
            "download",
            vec![installation_section(
                status.executable,
                status.installed,
                pt,
            )],
        );
        let profile = desktop.monitoring_profile()?;
        let shortcut = monitoring::shortcut_label(&monitoring::text(&profile.settings, "toggle_logging"), pt);
        let mut benchmarks = category(
            "benchmarks",
            "Benchmarks",
            "logs",
            vec![self.benchmarks.view(
                context.game_name.as_deref().unwrap_or("Benchmarks"), &shortcut, pt,
            )],
        );
        benchmarks.hide_header = true;
        categories.extend([editor, benchmarks, category(
            "reset", t(pt, "Redefinir", "Reset"), "repair",
            vec![section("", vec![Control::Row {
                label: t(pt, "Monitoramento neste jogo", "Monitoring for this game").into(),
                text: t(pt, "Volta a usar o perfil e o limite de FPS globais para este jogo.",
                    "Uses the global profile and FPS limit again for this game.").into(),
                controls: vec![Control::Button {
                    id: "game.reset".into(),
                    label: t(pt, "Redefinir monitoramento", "Reset monitoring").into(),
                    enabled: true,
                    danger: true,
                    confirmation: Some(t(pt, "Voltar a usar os ajustes globais neste jogo?",
                        "Use global settings for this game again?").into()),
                }],
            }])],
        )]);
        if status.installed {
            categories.push(install);
        } else {
            categories.insert(0, install);
        }
        Ok(View {
            title: title.into(),
            categories,
            refresh_ms,
            ..View::default()
        })
    }

}
