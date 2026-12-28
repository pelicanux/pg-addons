//! Preparing the backend and the model, one step after the other.
use super::{
    bounded, button, downloads, error, picker, runtime, tool_button, Control, RpcError, Service,
    Text, Value,
};
use peligames_addon_kit::{
    managed::Operation,
    native_ui::{ChoiceFile, Context, RadioChoice},
    protocol::TransferProgress,
};
use serde_json::json;
use std::path::{Path, PathBuf};

pub(super) const OPEN: &str = "model.setup.open";
pub(super) const CLOSE: &str = "model.setup.close";
const SOURCE: &str = "model.setup.source";
const PICK_BIN: &str = "model.setup.pick.bin";
const PICK_DLL: &str = "model.setup.pick.dll";
const BIN_EXTENSIONS: &[&str] = &["bin"];
const DLL_EXTENSIONS: &[&str] = &["dll", "zip"];
const CONTINUE: &str = "model.setup.continue.primary";
pub(super) const CACHE: &str = "runtime.cache.clear";

#[derive(Clone, Default)]
pub(super) struct Wizard {
    extract: bool,
    dll: Option<PathBuf>,
    bin: Option<PathBuf>,
}

impl Wizard {
    fn selected<'a>(&'a self, cached: &'a [(String, PathBuf)]) -> Option<&'a Path> {
        if self.extract {
            self.dll.as_deref()
        } else {
            self.bin
                .as_deref()
                .or_else(|| cached.first().map(|(_, path)| path.as_path()))
        }
    }
}

/// The preparation that is open in this page.
pub(super) fn open(service: &Service, context: &Context) -> Result<Option<Wizard>, RpcError> {
    let wizards = service.native.setup.lock();
    let wizards = wizards.map_err(|_| error("DLSSNR setup unavailable"))?;
    Ok(wizards.get(&context.game_id).cloned())
}

pub(super) fn configured(state: &runtime::State) -> bool {
    state.ready && state.models
}

/// The button of the card that gets the backend, here as wide as the one beside it, after what
/// the card says about it.
fn backend_step(t: &Text, card: Control) -> (Vec<Control>, Control) {
    let Control::StatusCard { body, actions, .. } = card else {
        return (vec![card], tool_button(t, "", "installed", "", false, None));
    };
    let wanted = [Operation::Download, Operation::Repair].map(|own| own.id(downloads::ID));
    let main = actions
        .into_iter()
        .next()
        .filter(|own| matches!(own, Control::LabeledButton { id, .. } if wanted.contains(id)));
    let mut main = main.unwrap_or_else(|| {
        let download = &wanted[0];
        tool_button(t, download, "installed", "connection-check", false, None)
    });
    if let Control::LabeledButton { stretch, .. } = &mut main {
        *stretch = true;
    }
    (body, main)
}

pub(super) fn controls(
    t: &Text,
    state: &runtime::State,
    backend: Control,
    context: &Context,
    wizard: &Wizard,
    cached: &[(String, PathBuf)],
) -> Vec<Control> {
    let blocked = context.running;
    let mut controls = vec![Control::IconHeading {
        icon: "sliders".into(),
        title: t.get("setup_title"),
        subtitle: String::new(),
        actions: vec![tool_button(t, CLOSE, "back", "hub-left", true, None)],
    }];
    if !context.graphics_devices.is_empty() {
        controls.push(note(
            "details-chip",
            format!(
                "{} · {}",
                t.get("detected_gpu"),
                context.graphics_devices.join(" · ")
            ),
        ));
    }
    controls.push(note("", t.get("backend_explainer")));
    let (told, main) = backend_step(t, backend);
    controls.extend(told);
    controls.push(Control::Split {
        left: vec![main],
        right: vec![picker(
            t,
            "runtime.import",
            "local_files",
            true,
            &[],
            !blocked,
        )],
        left_percent: 50,
    });
    if Path::new(&state.directory).is_dir() {
        controls.push(Control::Path {
            label: String::new(),
            path: state.directory.clone().into(),
        });
    } else {
        controls.push(Control::Row {
            label: t.get("component_folder"),
            text: state.directory.clone(),
            controls: Vec::new(),
        });
    }
    let model = vec![
        note("", t.get("dll_notice")),
        Control::ChoiceCards {
            id: SOURCE.into(),
            icons: vec!["backend-model-bin".into(), "menu-document".into()],
            pickers: [(PICK_BIN, BIN_EXTENSIONS), (PICK_DLL, DLL_EXTENSIONS)]
                .into_iter()
                .map(|(id, extensions)| ChoiceFile {
                    id: id.into(),
                    extensions: extensions.iter().map(|ext| ext.to_string()).collect(),
                })
                .collect(),
            value: if wizard.extract { "dll" } else { "bin" }.into(),
            enabled: state.ready && !blocked,
            choices: vec![
                RadioChoice {
                    value: "bin".into(),
                    label: t.get("existing_model"),
                    detail: if let Some(file) = wizard.bin.as_deref().and_then(Path::file_name) {
                        file.to_string_lossy().into_owned()
                    } else if cached.is_empty() {
                        t.get("choose_bin_hint")
                    } else {
                        let paths = cached
                            .iter()
                            .map(|(bits, _)| format!("{bits} {}", t.get("bits")))
                            .collect::<Vec<_>>()
                            .join(" · ");
                        format!("{} · {paths}", t.get("cache_found"))
                    },
                    enabled: true,
                },
                RadioChoice {
                    value: "dll".into(),
                    label: t.get("extract_dll"),
                    detail: wizard.dll.as_deref().and_then(Path::file_name).map_or_else(
                        || t.get("extract_dll_hint"),
                        |file| file.to_string_lossy().into_owned(),
                    ),
                    enabled: true,
                },
            ],
        },
    ];
    controls.push(Control::FormCard {
        heading: Box::new(heading("menu-cube", t.get("model_source"), String::new())),
        badge: String::new(),
        body: model,
    });
    controls.push(button(
        t,
        CONTINUE,
        "continue",
        state.ready && !blocked && wizard.selected(cached).is_some(),
        None,
    ));
    controls
}

fn heading(icon: &str, title: String, subtitle: String) -> Control {
    Control::IconHeading {
        icon: icon.into(),
        title,
        subtitle,
        actions: Vec::new(),
    }
}

fn note(icon: &str, text: String) -> Control {
    Control::AccentNote {
        icon: icon.into(),
        text,
    }
}

pub(super) fn action(
    service: &Service,
    root: &Path,
    context: &Context,
    t: &Text,
    id: &str,
    value: &str,
) -> Result<Option<Value>, RpcError> {
    if !matches!(id, OPEN | CLOSE | PICK_BIN | PICK_DLL | CONTINUE | CACHE) {
        return Ok(None);
    }
    if id == CACHE {
        return Ok(Some(json!({"clear_game_info_cache": true})));
    }
    let key = context.game_id.clone();
    let state = service.native.setup.clone();
    let mut drafts = state
        .lock()
        .map_err(|_| error("DLSSNR setup unavailable"))?;
    if id == OPEN {
        drafts.insert(key, Wizard::default());
        return Ok(Some(Value::Null));
    }
    if id == CLOSE {
        drafts.remove(&key);
        return Ok(Some(Value::Null));
    }
    let wizard = drafts
        .get_mut(&key)
        .ok_or_else(|| error(t.get("setup_open_first")))?;
    if matches!(id, PICK_BIN | PICK_DLL) {
        let path = PathBuf::from(value);
        let extract = id == PICK_DLL;
        let extensions = if extract {
            DLL_EXTENSIONS
        } else {
            BIN_EXTENSIONS
        };
        if !path.is_absolute()
            || !path.is_file()
            || !path
                .extension()
                .and_then(|ext| ext.to_str())
                .is_some_and(|ext| {
                    extensions
                        .iter()
                        .any(|allowed| ext.eq_ignore_ascii_case(allowed))
                })
        {
            return Err(error(t.get("setup_invalid_file")));
        }
        wizard.extract = extract;
        if extract {
            wizard.dll = Some(path);
        } else {
            wizard.bin = Some(path);
        }
    } else {
        if !runtime::state(root).map_err(error)?.ready {
            return Err(error(t.get("missing_architecture")));
        }
        let cached = runtime::cached_models(root);
        let selected = wizard
            .selected(&cached)
            .ok_or_else(|| error(t.get("setup_invalid_file")))?
            .to_owned();
        let extract = wizard.extract;
        drop(drafts);
        let root = root.to_owned();
        let job = service
            .jobs
            .start(&service.runtime, move |progress| async move {
                progress(TransferProgress {
                    phase: if extract {
                        "extracting-model"
                    } else {
                        "importing-model"
                    },
                    ..Default::default()
                });
                tokio::task::spawn_blocking(move || {
                    let result = if extract {
                        runtime::extract(&root, &selected)
                    } else {
                        runtime::import_models(&root, &selected)
                    }
                    .map_err(bounded)?;
                    if !result.models {
                        return Err("The backend did not produce the required model".into());
                    }
                    state
                        .lock()
                        .map_err(|_| "DLSSNR setup unavailable")?
                        .remove(&key);
                    Ok(Value::Null)
                })
                .await
                .map_err(|e| e.to_string())?
            })?;
        return Ok(Some(json!({"job": job})));
    }
    Ok(Some(Value::Null))
}
