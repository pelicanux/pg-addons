//! Per-game draft, controls and scoped mutations.
mod install_options;
mod logs;
#[cfg(test)]
mod tests;
mod tuning;

use super::TITLE;
use super::{
    button, category, choice, error, game, launch, row, row_with_hint, text, Category, Choice,
    Control, RpcError, Service, Text, Value,
};
use peligames_addon_kit::native_ui::{Context, RadioChoice, SwitchStyle};
use peligames_dlssnr_mochizuki::{runtime, script_runner::default_menu_shortcut};
use serde_json::json;
use std::path::{Path, PathBuf};

const ROUTES: [&str; 4] = ["optiscaler", "reshade", "vulkan", "dx9"];
const SHORTCUTS: [&str; 9] = [
    "Insert",
    "Home",
    "Page Up",
    "Page Down",
    "Delete",
    "F1",
    "F2",
    "F11",
    "F12",
];

#[derive(Clone)]
struct RemovalPrompt {
    category: &'static str,
    game_id: Option<String>,
}

const REMOVE_CONFIRM: &str = "game.remove.confirm";
pub(super) const REMOVE_CANCEL: &str = "game.remove.cancel";
pub(super) const REMOVE_DISMISS: &str = "game.remove.dismiss";

#[derive(Clone, Default)]
pub(super) struct Draft {
    bits: Option<String>,
    route: Option<String>,
    model: Option<String>,
    optiscaler_key: Option<String>,
    reshade_key: Option<String>,
    mixed_int4: Option<bool>,
    enabled: Option<bool>,
    renodx: Option<bool>,
    lumenite: Option<bool>,
    level: Option<u8>,
    optiscaler_dll: Option<String>,
    log: String,
    logs: Option<PathBuf>,
    removal: Option<RemovalPrompt>,
}

struct Game {
    inspection: game::State,
    draft: Draft,
    detected_bits: Option<&'static str>,
    available_bits: Vec<String>,
    menu_shortcuts: std::collections::BTreeMap<String, String>,
}

impl Game {
    fn route(&self) -> &str {
        let route = self
            .draft
            .route
            .as_deref()
            .or(self.inspection.route.as_deref())
            .unwrap_or("optiscaler");
        if route == "optiscaler" && self.inspection.bits == "32" {
            "reshade"
        } else {
            route
        }
    }

    fn shortcut(&self) -> &str {
        let route = self.route();
        let menu = menu_family(route);
        self.shortcut_draft(menu)
            .as_deref()
            .or_else(|| {
                self.inspection
                    .route
                    .as_deref()
                    .filter(|installed| menu_family(installed) == menu)
                    .map(|_| self.inspection.shortcut.as_str())
            })
            .or_else(|| {
                self.menu_shortcuts
                    .get(menu)
                    .map(String::as_str)
                    .filter(|key| SHORTCUTS.contains(key) || *key == "End")
            })
            .unwrap_or_else(|| default_menu_shortcut(route))
    }

    fn shortcut_draft(&self, menu: &str) -> &Option<String> {
        if menu == "optiscaler" {
            &self.draft.optiscaler_key
        } else {
            &self.draft.reshade_key
        }
    }

    fn installed(&self) -> bool {
        self.inspection.installation.dlssnr_installed
    }

    fn enabled(&self) -> bool {
        self.draft.enabled.unwrap_or_else(|| {
            self.inspection
                .settings
                .as_ref()
                .is_none_or(|state| state.enabled)
        })
    }

    fn renodx(&self) -> bool {
        self.draft.renodx.unwrap_or_else(|| {
            self.inspection
                .settings
                .as_ref()
                .is_some_and(|state| state.renodx)
        })
    }

    fn lumenite(&self) -> bool {
        self.route() != "optiscaler"
            && self.inspection.lumenite
            && self
                .draft
                .lumenite
                .unwrap_or(self.inspection.lumenite_selected)
    }

    fn can_install(&self) -> bool {
        self.detected_bits.is_some()
            && self.inspection.ready
            && self.inspection.original
            && !self.inspection.standalone_optiscaler
            && self.shortcut() != "End"
    }
}

fn menu_family(route: &str) -> &str {
    if route == "optiscaler" {
        "optiscaler"
    } else {
        "reshade"
    }
}

fn inspect(
    service: &Service,
    root: &Path,
    context: &Context,
    directory: &Path,
) -> Result<Game, RpcError> {
    let draft = service
        .native
        .games
        .lock()
        .map_err(|_| error("DLSSNR state unavailable"))?
        .get(directory)
        .cloned()
        .unwrap_or_default();
    let detected_bits = context.executable.as_deref().and_then(|executable| {
        let path = if executable.is_absolute() {
            executable.to_owned()
        } else {
            directory.join(executable)
        };
        let path = path.canonicalize().ok()?;
        let directory = directory.canonicalize().ok()?;
        (path.parent() == Some(directory.as_path()))
            .then(|| launch::bits(&path))
            .flatten()
    });
    let bits = draft.bits.as_deref().or(detected_bits).unwrap_or("64");
    Ok(Game {
        inspection: game::inspect(root, directory, bits).map_err(error)?,
        detected_bits,
        available_bits: runtime::state(root).map_err(error)?.architectures,
        menu_shortcuts: context.menu_shortcuts.clone(),
        draft,
    })
}

pub(super) fn overview(
    service: &Service,
    root: &Path,
    t: &Text,
    context: &Context,
) -> Result<Option<Category>, RpcError> {
    let Some(directory) = context
        .directory
        .as_deref()
        .filter(|_| !context.native_game)
    else {
        return Ok(None);
    };
    let game = inspect(service, root, context, directory)?;
    if !game.installed() {
        return Ok(None);
    }
    let enabled = game
        .inspection
        .settings
        .as_ref()
        .is_some_and(|settings| settings.enabled);
    let status = t.get(if enabled { "enabled" } else { "disabled" });
    let mut overview = category(
        t,
        "overview",
        "installed",
        "hub-neural",
        "settings_hint",
        vec![text(
            TITLE.into(),
            format!("{} · {status}", game.inspection.installation.status),
        )],
    );
    // The launcher shows it beside the name of the game only while it is on.
    overview.enabled = enabled;
    Ok(Some(overview))
}

pub(super) fn locked_categories(t: &Text) -> Vec<Category> {
    [
        ("prepare", "prepare", "settings"),
        ("settings", "settings", "sliders"),
        ("usage", "how_to", "library-info"),
        ("reset", "reset", "repair"),
    ]
    .into_iter()
    .map(|(id, key, glyph)| {
        let mut entry = category(t, id, key, glyph, "setup_required", Vec::new());
        entry.enabled = false;
        entry
    })
    .collect()
}

pub(super) fn categories(
    service: &Service,
    root: &Path,
    t: &Text,
    context: &Context,
) -> Result<Vec<Category>, RpcError> {
    if context.native_game {
        return Ok(vec![category(
            t,
            "prepare",
            "prepare",
            "settings",
            "native",
            Vec::new(),
        )]);
    }
    let Some(directory) = context.directory.as_deref() else {
        return Ok(vec![category(
            t,
            "prepare",
            "prepare",
            "settings",
            "choose_destination",
            vec![Control::Host {
                id: "choose-destination".into(),
                label: t.get("choose_folder"),
                enabled: !context.running,
            }],
        )]);
    };
    let game = inspect(service, root, context, directory)?;
    let enabled = !context.running;
    let recommend = context.optiscaler_recommended
        && game.detected_bits == Some("64")
        && game.inspection.bits == "64";
    let mut prepare = vec![
        destination(t, directory, enabled),
        text(
            TITLE.into(),
            game.inspection
                .installation
                .installed_dll
                .as_ref()
                .filter(|_| game.installed())
                .map(|dll| {
                    format!(
                        "{} · {} · {dll}",
                        t.get("installed"),
                        game.inspection.installation.status
                    )
                })
                .unwrap_or_else(|| t.get("not_installed")),
        ),
        pills(
            t,
            "game.route",
            "route",
            game.route(),
            if recommend {
                t.get("optiscaler_recommended")
            } else {
                String::new()
            },
            ROUTES
                .into_iter()
                .zip(["OptiScaler", "ReShade", "Vulkan", "DX9"])
                .map(|(value, label)| {
                    let allowed = value != "optiscaler" || game.inspection.bits == "64";
                    let hint = if !allowed {
                        "opti_64_only"
                    } else if value == "optiscaler" && game.inspection.nr_plugin {
                        "optiscaler_plugin"
                    } else {
                        value
                    };
                    option(value, label.into(), t.get(hint), allowed)
                }),
            enabled,
        ),
        pills(
            t,
            "game.bits",
            "architecture",
            &game.inspection.bits,
            game.detected_bits
                .map(|bits| format!("{bits} {} {}", t.get("bits"), t.get("recommended")))
                .unwrap_or_else(|| t.get("unknown_executable")),
            ["64", "32"].into_iter().map(|bits| {
                let ready = game.available_bits.iter().any(|item| item == bits);
                option(
                    bits,
                    format!("{bits} {}", t.get("bits")),
                    if ready {
                        String::new()
                    } else {
                        t.get("missing_architecture")
                    },
                    ready,
                )
            }),
            enabled,
        ),
    ];
    if let Some(loader) = install_options::loader_control(t, &game, enabled) {
        prepare.insert(3, loader);
    }
    prepare.extend(install_options::network_controls(t, &game, enabled));
    for warning in [
        (!game.inspection.ready).then_some("missing_architecture"),
        (game.inspection.ready && !game.inspection.original).then_some("complete_setup"),
        game.inspection
            .standalone_optiscaler
            .then_some("standalone_conflict"),
        game.detected_bits
            .is_some_and(|bits| bits != game.inspection.bits)
            .then_some("architecture_override"),
    ]
    .into_iter()
    .flatten()
    {
        prepare.push(text(String::new(), t.get(warning)));
    }
    let mut actions = vec![button(
        t,
        "game.install.primary",
        if game.installed() {
            "repair"
        } else {
            "install"
        },
        enabled && game.can_install(),
        None,
    )];
    if game.installed() {
        actions.push(button(t, "game.remove", "uninstall", enabled, None));
    }
    prepare.push(Control::Inline { controls: actions });
    prepare.push(text(String::new(), t.get("repair_hint")));

    let route = game.route();
    let default = default_menu_shortcut(route);
    let shortcut = game.shortcut();
    let mut keys: Vec<_> = SHORTCUTS
        .into_iter()
        .map(|key| {
            choice(
                key,
                if key == default {
                    format!("{key} ({})", t.get("default"))
                } else {
                    key.into()
                },
            )
        })
        .collect();
    if !SHORTCUTS.contains(&shortcut) {
        keys.insert(0, choice(shortcut, shortcut.into()));
    }
    let mut settings = vec![
        switch(
            "game.enabled",
            t.get("start_enabled"),
            t.get("startup_hint"),
            game.enabled(),
            enabled,
        ),
        switch(
            "game.renodx",
            "RenoDX".into(),
            t.get("renodx_hint"),
            game.renodx(),
            enabled,
        ),
        select(
            t,
            "game.shortcut",
            if route == "optiscaler" {
                "optiscaler_menu"
            } else {
                "reshade_menu"
            },
            shortcut,
            keys.into_iter(),
            enabled,
        ),
    ];
    if route != "optiscaler" && game.inspection.lumenite {
        settings.insert(
            0,
            pills(
                t,
                "game.lumenite",
                "motion_vectors",
                if game.lumenite() { "true" } else { "false" },
                t.get(if game.lumenite() {
                    "extra_download"
                } else {
                    "bundled_vectors"
                }),
                [
                    option("false", "VORT".into(), t.get("bundled_vectors"), true),
                    option("true", "LumeniteFX".into(), t.get("extra_download"), true),
                ]
                .into_iter(),
                enabled,
            ),
        );
    }
    if !game.inspection.unified_networks && game.inspection.mixed_int4 {
        settings.push(switch(
            "game.int4",
            t.get("int4"),
            t.get("network_optimized"),
            game.int4(),
            enabled && game.network() == "original",
        ));
    }
    if shortcut == "End" {
        settings.push(text(String::new(), t.get("end_conflict")));
    }
    settings.push(text(
        String::new(),
        t.get(if route == "optiscaler" && game.inspection.nr_plugin {
            "nr_menu"
        } else if route == "optiscaler" {
            "nr_menu_renodx"
        } else {
            "nr_menu_reshade"
        }),
    ));
    let mut usage = vec![Control::Host {
        id: "pelirun".into(),
        label: "PeliRun".into(),
        enabled: context.game_id.is_some() && enabled,
    }];
    usage.extend(logs::controls(t, root, &game, enabled));
    if !game.draft.log.is_empty() {
        usage.push(text(
            t.get("log"),
            game.draft
                .log
                .chars()
                .rev()
                .take(2500)
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .collect(),
        ));
    }
    let mut categories = vec![
        category(t, "prepare", "prepare", "settings", "prepare_hint", prepare),
        category(
            t,
            "settings",
            "settings",
            "sliders",
            "settings_hint",
            settings,
        ),
        category(t, "usage", "how_to", "library-info", "usage", usage),
        category(
            t,
            "reset",
            "reset",
            "repair",
            "repair_hint",
            vec![button(
                t,
                "game.reset",
                "uninstall",
                enabled && game.installed(),
                None,
            )],
        ),
    ];
    categories[1]
        .sections
        .extend(tuning::sections(t, &game, enabled));
    if let Some(prompt) = game
        .draft
        .removal
        .as_ref()
        .filter(|prompt| game.installed() && prompt.game_id == context.game_id)
    {
        if let Some(category) = categories
            .iter_mut()
            .find(|category| category.id == prompt.category)
        {
            category.sections[0]
                .controls
                .push(removal_dialog(t, directory, enabled));
        }
    }
    Ok(categories)
}

fn removal_dialog(t: &Text, directory: &Path, enabled: bool) -> Control {
    Control::Dialog {
        title: t.get("remove_game_title"),
        icon: "trash".into(),
        close_id: REMOVE_DISMISS.into(),
        close_label: t.get("cancel"),
        wide: false,
        controls: vec![
            text(String::new(), t.get("remove_game_hint")),
            text(
                t.get("destination"),
                directory.to_string_lossy().into_owned(),
            ),
        ],
        footer: vec![
            button(t, REMOVE_CANCEL, "cancel", true, None),
            Control::Button {
                id: REMOVE_CONFIRM.into(),
                label: t.get("remove_game_title"),
                enabled,
                danger: true,
                confirmation: None,
            },
        ],
    }
}

fn select(
    t: &Text,
    id: &str,
    key: &str,
    value: &str,
    choices: impl Iterator<Item = Choice>,
    enabled: bool,
) -> Control {
    row(
        t.get(key),
        Control::Select {
            id: id.into(),
            label: String::new(),
            value: value.into(),
            choices: choices.collect(),
            enabled,
        },
    )
}

fn option(value: &str, label: String, detail: String, enabled: bool) -> RadioChoice {
    RadioChoice {
        value: value.into(),
        label,
        detail,
        enabled,
    }
}

fn pills(
    t: &Text,
    id: &str,
    key: &str,
    value: &str,
    hint: String,
    choices: impl Iterator<Item = RadioChoice>,
    enabled: bool,
) -> Control {
    annotated_row(
        t.get(key),
        hint,
        Control::SegmentedOptions {
            id: id.into(),
            value: value.into(),
            choices: choices.collect(),
            enabled,
        },
    )
}

fn destination(t: &Text, directory: &Path, enabled: bool) -> Control {
    row_with_hint(
        t.get("destination"),
        directory.to_string_lossy().into_owned(),
        [
            ("choose-destination", "change_destination"),
            ("open-destination", "open"),
            ("copy-destination", "copy"),
        ]
        .into_iter()
        .map(|(id, label)| Control::Host {
            id: id.into(),
            label: t.get(label),
            enabled: id != "choose-destination" || enabled,
        })
        .collect(),
    )
}

fn annotated_row(label: String, hint: String, control: Control) -> Control {
    row_with_hint(label, hint, vec![control])
}

fn switch(id: &str, label: String, hint: String, checked: bool, enabled: bool) -> Control {
    annotated_row(
        label,
        hint,
        Control::Switch {
            id: id.into(),
            label: String::new(),
            hint: String::new(),
            appearance: SwitchStyle::Rail,
            checked,
            enabled,
            on: "true".into(),
            off: "false".into(),
        },
    )
}

pub(super) fn action(
    service: &Service,
    root: PathBuf,
    context: Context,
    t: &Text,
    id: &str,
    value: String,
) -> Result<Value, RpcError> {
    if context.native_game {
        return Err(error(t.get("native")));
    }
    let directory = context
        .directory
        .as_deref()
        .ok_or_else(|| error(t.get("choose_destination")))?;
    let mut current = inspect(service, &root, &context, directory)?;
    if id == logs::COLLECT {
        return logs::collect(service, root, &context, current, directory);
    }
    let mut draft = current.draft.clone();
    let mut mutation = None;
    let mut response = Value::Null;
    match id {
        _ if tuning::owns(id) => mutation = Some(tuning::action(&current, id, &value)?),
        "game.bits" if current.available_bits.contains(&value) => {
            draft.bits = Some(value);
            draft.model = None;
            draft.level = None;
        }
        "game.route"
            if ROUTES.contains(&value.as_str())
                && (value != "optiscaler" || current.inspection.bits == "64") =>
        {
            draft.route = Some(value);
        }
        "game.optiscaler-dll"
            if current.chooses_optiscaler_dll()
                && current.inspection.optiscaler_dlls.contains(&value.as_str()) =>
        {
            draft.optiscaler_dll = Some(value);
        }
        "game.network" if current.network_enabled(&value) => {
            draft.model = Some(value);
            draft.level = None;
        }
        "game.lumenite" if current.route() != "optiscaler" && current.inspection.lumenite => {
            draft.lumenite = Some(flag(&value)?)
        }
        "game.int4"
            if !current.inspection.unified_networks
                && current.inspection.mixed_int4
                && current.network() == "original" =>
        {
            draft.mixed_int4 = Some(flag(&value)?)
        }
        "game.enabled" | "game.renodx" => {
            if id == "game.enabled" {
                draft.enabled = Some(flag(&value)?);
            } else {
                draft.renodx = Some(flag(&value)?);
            }
            if current.installed() {
                current.draft = draft.clone();
                mutation = Some(game::Action::Startup {
                    enabled: current.enabled(),
                    renodx: Some(current.renodx()),
                });
            }
        }
        "game.shortcut" if SHORTCUTS.contains(&value.as_str()) => {
            let menu = menu_family(current.route());
            response = json!({ "dlssnr_menu_shortcut": { "menu": menu, "key": &value } });
            if current
                .inspection
                .route
                .as_deref()
                .is_some_and(|installed| menu_family(installed) == menu)
            {
                mutation = Some(game::Action::Shortcut {
                    key: value.clone(),
                    route: current.route().into(),
                });
            }
            if menu == "optiscaler" {
                draft.optiscaler_key = Some(value);
            } else {
                draft.reshade_key = Some(value);
            }
        }
        "game.level" => {
            let (network, quality) = current
                .quality()
                .ok_or_else(|| error("Invalid network quality"))?;
            let level = value
                .parse::<u8>()
                .ok()
                .filter(|level| quality.levels.contains(level))
                .ok_or_else(|| error("Invalid network quality"))?;
            if quality.installed {
                mutation = Some(game::Action::Optimized { level, network });
            }
            draft.level = Some(level);
        }
        "game.install.primary" if current.can_install() => {
            mutation = Some(game::Action::Install {
                route: current.route().into(),
                model: Some(current.model()),
                int4: current.int4(),
                renodx: current.renodx(),
                lumenite: current.lumenite(),
                enabled: current.enabled(),
                optimized_layers: current.level(),
                optiscaler_dll: current.optiscaler_dll().map(str::to_owned),
                shortcut: current.shortcut().into(),
            });
        }
        "game.remove" | "game.reset" if current.installed() => {
            draft.removal = Some(RemovalPrompt {
                category: if id == "game.reset" {
                    "reset"
                } else {
                    "prepare"
                },
                game_id: context.game_id.clone(),
            });
        }
        REMOVE_CANCEL | REMOVE_DISMISS
            if draft
                .removal
                .as_ref()
                .is_some_and(|prompt| prompt.game_id == context.game_id) =>
        {
            draft.removal = None;
        }
        REMOVE_CONFIRM
            if current.installed()
                && draft
                    .removal
                    .as_ref()
                    .is_some_and(|prompt| prompt.game_id == context.game_id) =>
        {
            mutation = Some(game::Action::Remove);
        }
        _ => return Err(error("Invalid DLSSNR game action")),
    }
    let directory = directory.to_owned();
    let drafts = service.native.games.clone();
    let Some(mutation) = mutation else {
        drafts
            .lock()
            .map_err(|_| error("DLSSNR state unavailable"))?
            .insert(directory, draft);
        return Ok(response);
    };
    let route = match &mutation {
        game::Action::Install { route, .. } => Some(route.clone()),
        _ => None,
    };
    let removing = matches!(&mutation, game::Action::Remove);
    let bits = if removing {
        current
            .detected_bits
            .map(str::to_owned)
            .unwrap_or(current.inspection.bits)
    } else {
        current.inspection.bits
    };
    let job = service.jobs.start(&service.runtime, move |_| async move {
        tokio::task::spawn_blocking(move || {
            let output =
                game::mutate(&root, &directory, &bits, mutation).map_err(super::bounded)?;
            let result = if let Some(route) = route {
                json!({"launch": {"line": launch::options(&output, &route)}})
            } else if removing {
                draft = Draft::default();
                json!({"launch": {"line": null}})
            } else {
                response
            };
            if !output.is_empty() {
                draft.log = super::bounded(output);
            }
            drafts
                .lock()
                .map_err(|_| "DLSSNR state unavailable")?
                .insert(directory, draft);
            Ok(result)
        })
        .await
        .map_err(|error| error.to_string())?
    })?;
    Ok(json!({"job": job}))
}

fn flag(value: &str) -> Result<bool, RpcError> {
    value.parse().map_err(|_| error("Invalid DLSSNR switch"))
}
