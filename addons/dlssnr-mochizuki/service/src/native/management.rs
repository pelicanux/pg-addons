//! "Gerenciar": the downloaded backend, shared by every game.
use super::{
    button, category, downloads, lumenite_copy, picker, runtime, setup, tool_button, Category,
    Control, RpcError, Service, Text,
};
use peligames_addon_kit::{
    managed::{Component, Particular},
    native_ui::{Context, StatusTone},
};
use std::path::Path;

pub(super) fn management(
    service: &Service,
    root: &Path,
    t: &Text,
    state: &runtime::State,
    context: &Context,
) -> Result<Category, RpcError> {
    let blocked = context.running;
    let backend = card(service, root, t, state, blocked);
    if let Some(wizard) = setup::open(service, context)? {
        let cached = runtime::cached_models(root);
        let controls = setup::controls(t, state, backend, context, &wizard, &cached);
        let mut page = page(t, "next_model_hint", controls);
        page.hide_header = true;
        return Ok(page);
    }
    // Broken files are repaired in the card, without preparing everything again.
    if !setup::configured(state) && !state.incomplete {
        let card = Control::StatusCard {
            icon: "mango-graphics".into(),
            tone: StatusTone::Accent,
            title: t.get("setup_required"),
            subtitle: t.get("setup_required_hint"),
            body: Vec::new(),
            actions: vec![button(t, setup::OPEN, "configure", !blocked, None)],
        };
        return Ok(page(t, "manage_backend_hint", vec![card]));
    }
    let import = picker(t, "runtime.import", "import", true, &[], !blocked);
    let model = vec![
        tool_button(t, setup::OPEN, "reconfigure", "repair", !blocked, None),
        tool_button(
            t,
            setup::CACHE,
            "clear_cache",
            "hub-trash",
            !blocked,
            Some("clear_cache_hint"),
        ),
    ];
    let controls = vec![
        backend,
        row(t, "local_backend", "local_backend_hint", vec![import]),
        lumenite_copy::control(t, root, !blocked),
        row(t, "next_model", "next_model_hint", model),
    ];
    Ok(page(t, "manage_backend_hint", controls))
}

fn page(t: &Text, hint: &str, controls: Vec<Control>) -> Category {
    category(t, "management", "manage", "settings", hint, controls)
}

fn row(t: &Text, key: &str, hint: &str, controls: Vec<Control>) -> Control {
    super::row_with_hint(t.get(key), t.get(hint), controls)
}

/// The state of the backend and what can be done about it.
fn card(service: &Service, root: &Path, t: &Text, state: &runtime::State, locked: bool) -> Control {
    let known = downloads::known(root);
    let imported = state.current.as_deref() == Some(runtime::IMPORTED);
    let version = if imported {
        t.get("imported_version")
    } else {
        downloads::number(state.current.as_deref().unwrap_or_default()).into()
    };
    let stored = state.ready || state.incomplete;
    let repair = if imported {
        "repair_imported_hint"
    } else {
        "repair_backend_hint"
    };
    let component = Component {
        id: downloads::ID,
        language: t.language(),
        title: "DLSSNR-AMD",
        text: "RDNA 4 · RX 9000",
        installed: stored.then_some(version.as_str()),
        latest: known.as_ref().and_then(|known| known.latest.as_deref()),
        checked: known.as_ref().map(|known| known.checked),
        status: service.native.activity.status(downloads::ID),
        folder: Path::new(&state.directory),
        repair_question: &t.get(repair),
        remove_question: &t.get("remove_hint"),
        details: Vec::new(),
    };
    component.card_of(Particular {
        incomplete: state.incomplete,
        locked,
        ..Default::default()
    })
}
