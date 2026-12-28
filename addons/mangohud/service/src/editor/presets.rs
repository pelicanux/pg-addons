//! The person's presets: the one that is loaded, and saving or deleting them.
use super::rows::heading;
use crate::view::{button, choice, t};
use peligames_addon_kit::native_ui::Control;
use peligames_desktop::monitoring::Preset;

pub(super) fn controls(
    saved: &[Preset],
    loaded: Option<&str>,
    saving: bool,
    pt: bool,
) -> Vec<Control> {
    let hint = match loaded {
        Some(name) if pt => format!("O que você mudar aqui fica salvo em “{name}”."),
        Some(name) => format!("What you change here is saved in “{name}”."),
        None if saved.is_empty() => t(
            pt,
            "Guarde os ajustes atuais para usar de novo quando quiser.",
            "Keep the current settings to use them again later.",
        )
        .into(),
        None => t(
            pt,
            "Escolha um para carregar ou guarde os ajustes atuais.",
            "Choose one to load or keep the current settings.",
        )
        .into(),
    };
    let none = if loaded.is_some() {
        t(pt, "Nenhum preset", "No preset")
    } else {
        t(pt, "Escolha um preset", "Choose a preset")
    };
    let mut choices = vec![choice("", none)];
    choices.extend(
        saved
            .iter()
            .map(|preset| choice(&preset.name, &preset.name)),
    );
    let mut controls = vec![
        heading(t(pt, "Meus presets", "My presets"), &hint, ""),
        Control::Inline {
            controls: vec![
                Control::Select {
                    id: "profile.select-preset".into(),
                    label: String::new(),
                    value: loaded.unwrap_or_default().into(),
                    choices,
                    enabled: !saved.is_empty(),
                },
                if saving {
                    button("profile.cancel-save", t(pt, "Cancelar", "Cancel"))
                } else {
                    button(
                        "profile.open-save",
                        t(pt, "Salvar preset atual", "Save current preset"),
                    )
                },
                Control::Button {
                    id: "profile.remove".into(),
                    label: t(pt, "Excluir", "Delete").into(),
                    enabled: loaded.is_some(),
                    danger: false,
                    confirmation: Some(
                        t(
                            pt,
                            "Excluir o preset selecionado?",
                            "Delete the selected preset?",
                        )
                        .into(),
                    ),
                },
            ],
        },
    ];
    if saving {
        controls.push(Control::Input {
            id: "profile.save".into(),
            label: String::new(),
            placeholder: t(pt, "Nome do preset", "Preset name").into(),
            value: String::new(),
            submit_label: t(pt, "Salvar", "Save").into(),
            enabled: true,
        });
    }
    controls
}
