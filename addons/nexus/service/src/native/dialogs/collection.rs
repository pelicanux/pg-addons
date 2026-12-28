//! Nexus Collections dialog: link/nxm input, revision plan with required/optional mods & FOMOD replay.
use crate::commands::api::{self, AccountState, GameView};
use crate::native::{Service, UiState, UiText, rpc_err, state::Subpage};
use peligames_addon_kit::native_ui::{Choice, Control, Section, Subpage as UiSubpage};
use serde_json::{Value, json};

/// Far above any real collection, and still a page the host accepts.
const SHOWN: usize = 1000;

fn section(
    t: &UiText,
    state: &UiState,
    game: &GameView,
    account: &AccountState,
) -> Section {
    let mut controls = vec![
        Control::Input {
            id: "collection.inspect".into(),
            label: t.pick("Link da coleção", "Collection link").into(),
            placeholder: "https://www.nexusmods.com/games/.../collections/...".into(),
            value: state.collection.reference.clone(),
            submit_label: t.pick("Buscar coleção", "Load collection").into(),
            enabled: account.account.is_some(),
        },
        Control::Text {
            label: String::new(),
            text: t.pick(
                "Cole o link da página da coleção no Nexus. Os mods dela vão para Downloads e são instalados com as escolhas de quem montou a coleção.",
                "Paste the link of the collection's page on Nexus. Its mods go to Downloads and are installed with the choices of whoever made it.",
            )
            .into(),
        },
    ];

    if let Some(plan) = &state.collection.plan {
        let req_count = plan.mods.iter().filter(|m| !m.optional).count();
        let opt_count = plan.mods.iter().filter(|m| m.optional).count();
        let pending = plan
            .mods
            .iter()
            .filter(|m| !m.present && (!m.optional || state.collection.optional.contains(&m.file_id)))
            .count();
        controls.push(Control::Text {
            label: format!("{} · {} {}", plan.name, t.pick("Revisão", "Revision"), plan.revision),
            text: format!(
                "{req_count} {} · {opt_count} {}",
                t.pick("obrigatórios", "required"),
                t.pick("opcionais", "optional")
            ),
        });
        for m in plan.mods.iter().filter(|m| !m.optional).take(SHOWN) {
            controls.push(Control::Row {
                label: m.name.clone(),
                text: format!(
                    "v{}{} · {}",
                    m.version,
                    size_suffix(m.size),
                    if m.present {
                        t.pick("Já na biblioteca", "Present")
                    } else {
                        t.pick("Obrigatório", "Required")
                    }
                ),
                controls: Vec::new(),
            });
        }
        for m in plan.mods.iter().filter(|m| m.optional).take(SHOWN) {
            controls.push(Control::Check {
                id: format!("collection.opt.{}", m.file_id),
                label: m.name.clone(),
                hint: format!(
                    "v{}{} · {}",
                    m.version,
                    size_suffix(m.size),
                    if m.present {
                        t.pick("Já na biblioteca", "Present")
                    } else {
                        &m.file_name
                    }
                ),
                checked: m.present || state.collection.optional.contains(&m.file_id),
                enabled: !m.present && state.collection.last_result.is_none(),
            });
        }
        if state.collection.last_result.is_none() {
            controls.push(Control::Button {
                id: "collection.install.primary".into(),
                label: format!("{} ({pending})", t.pick("Instalar coleção", "Install collection")),
                enabled: !game.running && pending > 0,
                danger: false,
                confirmation: None,
            });
        }
    }

    if let Some(res) = &state.collection.last_result {
        let queued = res["queued"].as_u64().unwrap_or(0);
        let present = res["present"].as_u64().unwrap_or(0);
        let manifest_err = res["manifest_error"].as_str();
        controls.push(Control::Text {
            label: t.pick("Coleção em Downloads", "Collection in Downloads").into(),
            text: format!(
                "{queued} {} · {present} {}{}",
                t.pick("na fila", "queued"),
                t.pick("já instalados", "already present"),
                manifest_err
                    .map(|e| format!("\n{}: {e}", t.pick("As escolhas da coleção não puderam ser lidas", "The collection's choices could not be read")))
                    .unwrap_or_default()
            ),
        });
    }

    Section {
        title: t.pick("Coleção Nexus", "Nexus Collection").into(),
        columns: false,
        controls,
    }
}

pub(crate) fn subpage(
    t: &UiText,
    state: &UiState,
    game: &GameView,
    account: &AccountState,
) -> UiSubpage {
    let sections = if account.account.is_none() {
        vec![Section {
            title: String::new(),
            columns: false,
            controls: vec![crate::native::connection::account_gate_callout(t, account)],
        }]
    } else {
        vec![section(t, state, game, account)]
    };

    UiSubpage {
        title: t.pick("Coleção", "Collection").into(),
        subtitle: game.name.clone(),
        breadcrumbs: vec![
            Choice { value: "dialog.close".into(), label: game.name.clone() },
            Choice { value: String::new(), label: t.pick("Coleção", "Collection").into() },
        ],
        back_id: "dialog.close".into(),
        back_label: t.pick("Fechar", "Close").into(),
        fullscreen: false,
        sections,
    }
}

pub(crate) fn handle_action(
    svc: &mut Service,
    game_id: &str,
    id: &str,
    val: &str,
    t: &UiText,
) -> Result<Option<Value>, peligames_addon_kit::protocol::RpcError> {
    if id == "collection.open" {
        svc.state.subpage = Some(Subpage::Collection);
        return Ok(Some(json!({ "ok": true })));
    }
    if id == "collection.inspect" {
        svc.state.collection.reference = val.trim().to_string();
        svc.state.collection.last_result = None;
        let plan = svc
            .rt
            .block_on(api::load_collection(game_id, val.trim()))
            .map_err(|e| rpc_err(&e))?;
        svc.state.collection.optional.clear();
        svc.state.collection.plan = Some(plan);
        return Ok(Some(json!({ "ok": true })));
    }
    if let Some(fid_str) = id.strip_prefix("collection.opt.") {
        if let Ok(fid) = fid_str.parse::<u64>() {
            if val == "true" {
                svc.state.collection.optional.insert(fid);
            } else {
                svc.state.collection.optional.remove(&fid);
            }
        }
        return Ok(Some(json!({ "ok": true })));
    }
    if id == "collection.install.primary" {
        let Some(plan) = &svc.state.collection.plan else {
            return Ok(Some(json!({ "ok": true })));
        };
        let pinned_ref = format!(
            "https://www.nexusmods.com/games/{}/collections/{}/revisions/{}",
            plan.domain, plan.slug, plan.revision
        );
        let opt: Vec<u64> = svc.state.collection.optional.iter().copied().collect();
        let res = svc
            .rt
            .block_on(api::install_collection(game_id, &pinned_ref, opt))
            .map_err(|e| rpc_err(&e))?;
        svc.state.subpage = None;
        svc.state.pending_select_category = Some("downloads".into());
        let queued = res["queued"].as_u64().unwrap_or(0);
        svc.state.collection.last_result = Some(res);
        svc.state.note = Some(format!(
            "{queued} {}",
            t.pick("arquivos da coleção estão em Downloads.", "collection files are in Downloads.")
        ));
        return Ok(Some(json!({ "ok": true })));
    }
    Ok(None)
}

fn size_suffix(bytes: Option<u64>) -> String {
    match bytes {
        Some(b) if b >= 1_048_576 => format!(" · {:.1} MB", b as f64 / 1_048_576.),
        Some(b) if b > 0 => format!(" · {} KB", (b / 1024).max(1)),
        _ => String::new(),
    }
}
