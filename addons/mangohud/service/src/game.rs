use crate::view::{choice, select, t};
use peligames_addon_kit::native_ui::{Context, Control, SwitchStyle};
use peligames_desktop::{
    DesktopServices,
    details_settings::{AdvancedSettings, EntrySettings},
    library::{LibraryGame, Sources},
    monitoring::{self, Preset},
};

fn find(desktop: &DesktopServices, context: &Context) -> Result<(Sources, LibraryGame), String> {
    let id = context.game_id.as_deref().ok_or("Jogo indisponível.")?;
    let sources = Sources {
        home: dirs::home_dir().ok_or("Pasta pessoal indisponível.")?,
        peligames_config: desktop.root().to_path_buf(),
    };
    let game = desktop
        .discover_library(&sources)?
        .games
        .into_iter()
        .find(|game| {
            game.id() == id && context.launcher.as_deref() == Some(game.info.launcher.as_str())
        })
        .ok_or("Jogo indisponível na biblioteca.")?;
    Ok((sources, game))
}

pub fn current(desktop: &DesktopServices, context: &Context) -> Result<AdvancedSettings, String> {
    let (sources, game) = find(desktop, context)?;
    desktop.game_advanced_settings(&sources, &game)
}

fn presets(
    desktop: &DesktopServices,
    global: &monitoring::Settings,
) -> Result<Vec<(String, Preset)>, String> {
    let mut items: Vec<_> = monitoring::editor()
        .PRESETS
        .into_iter()
        .map(|item| {
            let settings = monitoring::apply_preset(&item.id, global);
            (
                format!("builtin:{}", item.id),
                Preset {
                    name: item.name,
                    settings,
                },
            )
        })
        .collect();
    for preset in desktop.monitoring_presets()? {
        items.push((format!("user:{}", preset.name), preset));
    }
    Ok(items)
}

pub fn save(
    desktop: &DesktopServices,
    context: &Context,
    id: &str,
    value: &str,
) -> Result<(), String> {
    let (sources, game) = find(desktop, context)?;
    if (id, value) == ("game.preset", "saved") {
        return Ok(());
    }
    let meta = desktop.game_metadata(&sources, &game)?;
    let mut settings = desktop.game_advanced_settings(&sources, &game)?;
    let value = value.trim();
    match (id, value) {
        ("game.reset", _) => {
            settings.mangohud_preset = None;
            settings.mangohud_fps_limit = None;
            settings.mangohud_enabled = None;
            settings.options.insert("mangohud".into(), false);
            settings.options.insert("mangohud_env".into(), false);
        }
        ("game.enabled", "global") => {
            settings.mangohud_enabled = None;
            settings.options.insert("mangohud".into(), false);
            settings.options.insert("mangohud_env".into(), false);
        }
        ("game.enabled", "on" | "off") => {
            let enabled = value == "on";
            if enabled {
                require_mangohud(desktop, context)?;
            }
            settings.mangohud_enabled = Some(enabled);
            settings.options.insert("mangohud".into(), enabled);
            settings.options.insert("mangohud_env".into(), false);
        }
        ("game.limit" | "game.limit.quick", "") => settings.mangohud_fps_limit = None,
        ("game.limit" | "game.limit.quick", _) => {
            let fps = parse_fps(value, 0, context)?;
            if fps > 0 {
                require_mangohud(desktop, context)?;
            }
            settings.mangohud_fps_limit = Some(fps);
        }
        ("game.background-fps.enabled", "off") => settings.background_fps = None,
        ("game.background-fps.enabled", "on") => {
            require_overlay(&settings, context)?;
            require_mangohud(desktop, context)?;
            settings.background_fps = Some(0);
        }
        ("game.background-fps" | "game.background-fps.quick", _) => {
            require_overlay(&settings, context)?;
            require_mangohud(desktop, context)?;
            settings.background_fps = Some(if value.is_empty() {
                0
            } else {
                parse_fps(value, u32::from(id == "game.background-fps"), context)?
            });
        }
        ("game.preset", "global") => settings.mangohud_preset = None,
        ("game.preset", _) => {
            let global = desktop.monitoring_profile()?.settings;
            settings.mangohud_preset = Some(
                presets(desktop, &global)?
                    .into_iter()
                    .find(|(id, _)| id == value)
                    .ok_or("Perfil indisponível.")?
                    .1,
            );
        }
        _ => return Err("Configuração do jogo inválida.".into()),
    }
    desktop.configure_details(
        &sources,
        &game,
        EntrySettings {
            path: game.id().to_owned(),
            name: game.info.name.clone(),
            proton: meta.proton.unwrap_or_default(),
            executable: meta.executable.unwrap_or_default(),
            prefix: meta.prefix,
            advanced: Some(settings),
        },
        None,
    )?;
    Ok(())
}

fn require_mangohud(desktop: &DesktopServices, context: &Context) -> Result<(), String> {
    if desktop.monitoring_status().installed {
        Ok(())
    } else {
        Err(t(
            context.language.starts_with("pt"),
            "Instale o MangoHUD pela aba Instalação.",
            "Set up MangoHUD in Installation.",
        )
        .into())
    }
}

fn require_overlay(settings: &AdvancedSettings, context: &Context) -> Result<(), String> {
    if settings.overlay_enabled == Some(true) {
        Ok(())
    } else {
        Err(t(
            context.language.starts_with("pt"),
            "Ative o Overlay PeliGames nas opções do jogo.",
            "Enable the PeliGames overlay in the game's options.",
        )
        .into())
    }
}

fn parse_fps(value: &str, min: u32, context: &Context) -> Result<u32, String> {
    value
        .parse::<u32>()
        .ok()
        .filter(|value| (min..=1000).contains(value))
        .ok_or_else(|| {
            if context.language.starts_with("pt") {
                format!("Informe um limite de FPS entre {min} e 1000.")
            } else {
                format!("Enter a frame rate limit between {min} and 1000.")
            }
        })
}

fn copy(pt: bool, key: &str) -> String {
    use std::sync::OnceLock;
    static PT: OnceLock<serde_json::Value> = OnceLock::new();
    static EN: OnceLock<serde_json::Value> = OnceLock::new();
    let translations = if pt {
        PT.get_or_init(|| {
            serde_json::from_str(include_str!(
                "../../ui/locales/pt-BR.json"
            ))
            .expect("Portuguese monitoring translations")
        })
    } else {
        EN.get_or_init(|| {
            serde_json::from_str(include_str!(
                "../../ui/locales/en.json"
            ))
            .expect("English monitoring translations")
        })
    };
    translations[key]
        .as_str()
        .expect("Monitoring translation key")
        .into()
}

fn row(label: String, text: String, controls: Vec<Control>) -> Control {
    Control::Row {
        label,
        text,
        controls,
    }
}

fn limit_row(pt: bool, background: bool, frames_generated: bool, value: Option<u32>) -> Control {
    let (label, field, quick, choices, placeholder) = if background {
        (
            "background_fps",
            "game.background-fps",
            "game.background-fps.quick",
            &[0, 30, 60][..],
            "custom_fps",
        )
    } else {
        (
            if frames_generated {
                "limit_total_fps"
            } else {
                "limit_fps"
            },
            "game.limit",
            "game.limit.quick",
            &[0, 60, 120, 144][..],
            "default",
        )
    };
    let choices = choices
        .iter()
        .map(|&fps| {
            let label = if fps == 0 {
                copy(pt, if background { "automatic" } else { "unlimited" })
            } else {
                fps.to_string()
            };
            choice(fps.to_string(), label)
        })
        .collect();
    row(
        copy(pt, label),
        String::new(),
        vec![
            Control::Segmented {
                id: quick.into(),
                value: value.map(|fps| fps.to_string()).unwrap_or_default(),
                choices,
            },
            Control::OptionalNumberField {
                id: field.into(),
                value: value.filter(|&fps| !background || fps != 0),
                min: u32::from(background),
                max: 1000,
                step: 1,
                placeholder: copy(pt, placeholder),
            },
        ],
    )
}

pub(super) fn controls(
    desktop: &DesktopServices,
    context: &Context,
    installed: bool,
) -> Result<Vec<Control>, String> {
    let pt = context.language.starts_with("pt");
    let current = match current(desktop, context) {
        Ok(settings) => settings,
        Err(error) => {
            return Ok(vec![Control::Text {
                label: t(pt, "Configuração por jogo", "Per-game configuration").into(),
                text: error,
            }]);
        }
    };
    let global = desktop.monitoring_profile()?.settings;
    let enabled = current.mangohud_enabled.unwrap_or_else(|| {
        ["mangohud", "mangohud_env"]
            .iter()
            .any(|&id| current.options.get(id) == Some(&true))
            || monitoring::enabled(&global, "launcher_enabled")
    });
    let mut choices = vec![choice("global", copy(pt, "use_global_profile"))];
    // A game stores a snapshot. Keep it selectable even if its source preset changed.
    let selected = if let Some(preset) = &current.mangohud_preset {
        choices.push(choice("saved", &preset.name));
        "saved"
    } else {
        "global"
    };
    choices.extend(
        presets(desktop, &global)?
            .into_iter()
            .map(|(id, preset)| choice(id, preset.name)),
    );

    let frames_generated = has_frame_generation(desktop, &current);
    let mut body = vec![
        row(
            copy(pt, "show_monitoring_mangohud"),
            copy(pt, "fps_temperature_and_hardware_usage"),
            vec![Control::Switch {
                appearance: SwitchStyle::Round,
                id: "game.enabled".into(),
                label: String::new(),
                hint: String::new(),
                enabled: installed || enabled,
                checked: enabled,
                on: "on".into(),
                off: "off".into(),
            }],
        ),
        row(
            copy(pt, "mangohud_preset"),
            copy(
                pt,
                "appearance_for_this_game_only_does_not_change_the_global_profile_or_fps_limits",
            ),
            vec![select("game.preset", "", selected, choices)],
        ),
        limit_row(pt, false, frames_generated, current.mangohud_fps_limit),
        Control::Text {
            label: String::new(),
            text: copy(
                pt,
                "the_limit_applies_only_to_this_game_even_with_the_hud_hidden_leave_blank_to_use_the_glob",
            ),
        },
    ];
    if frames_generated {
        body.push(Control::Text {
            label: String::new(),
            text: copy(
                pt,
                "with_frame_generation_mangohud_measures_and_limits_total",
            ),
        });
    }
    body.push(row(
        copy(pt, "limit_fps_when_unfocused"),
        copy(
            pt,
            "uses_mangohud_while_the_overlay_is_loaded_even_with_both_panels_hidden",
        ),
        vec![Control::Switch {
            appearance: SwitchStyle::Round,
            id: "game.background-fps.enabled".into(),
            label: String::new(),
            hint: String::new(),
            enabled: current.overlay_enabled == Some(true)
                && (installed || current.background_fps.is_some()),
            checked: current.background_fps.is_some(),
            on: "on".into(),
            off: "off".into(),
        }],
    ));
    if current.background_fps.is_some() {
        body.push(limit_row(pt, true, false, current.background_fps));
        body.push(Control::Text {
            label: String::new(),
            text: copy(pt, "automatic_uses_mangohud_s_lowest_positive_limit_or_30_fps_if_none_restores_the_configure"),
        });
    }
    if !installed {
        body.push(Control::Text {
            label: String::new(),
            text: t(pt, "Instale o MangoHUD pela aba Instalação para ativar o monitoramento e os limitadores.", "Set up MangoHUD in Installation to enable monitoring and frame limits.").into(),
        });
    }
    Ok(vec![
        Control::FormCard {
            heading: Box::new(Control::SettingsHeading {
                title: copy(pt, "monitoring_and_fps"),
                hint: String::new(),
                badge: String::new(),
                accent: false,
            }),
            badge: String::new(),
            body,
        },
        Control::Inline {
            controls: vec![
                Control::Host {
                    id: "feature-report".into(),
                    label: t(pt, "Reportar erro", "Report issue").into(),
                    enabled: true,
                },
            ],
        },
    ])
}

fn has_frame_generation(desktop: &DesktopServices, settings: &AdvancedSettings) -> bool {
    if settings.addon_launch.is_empty() && settings.legacy_extensions.is_empty() {
        return false;
    }
    desktop.addon_overview().is_ok_and(|overview| {
        overview.state.addons.iter().any(|(id, addon)| {
            addon.enabled
                && addon
                    .selected
                    .as_ref()
                    .and_then(|version| addon.versions.get(version))
                    .is_some_and(|version| {
                        peligames_desktop::addons::category(&version.manifest) == "frame-generation"
                    })
                && settings.addon_launch.get(id).map_or_else(
                    || {
                        settings
                            .legacy_extensions
                            .get(id)
                            .and_then(|data| data["enabled"].as_bool())
                            == Some(true)
                    },
                    |selection| selection.enabled,
                )
        })
    })
}
