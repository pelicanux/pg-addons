//! Mod subpages: (i) ModInspector (overrides, extender errors, requirements), FOMOD/BAIN + Replacer wizard, ManualRoot.
use super::{
    catalog::{browse::effective_domain, detail::requirements_section},
    mods_tab::resolve_mod_id,
    state::{FomodDraft, Subpage},
    Service, UiText, rpc_err, safe_id,
};
use crate::commands::api::{self, GameView};
use peligames_addon_kit::native_ui::{Choice, Control, RadioChoice, Section, Subpage as UiSubpage};
use serde_json::{Value, json};
use std::collections::BTreeSet;

pub(crate) fn inspector_subpage(
    t: &UiText,
    game: &GameView,
    mod_id: &str,
    overrides: &[(String, String, Vec<String>)],
    checks: Option<&Value>,
) -> UiSubpage {
    let Some(m) = game.mods.iter().find(|item| item.id == mod_id) else {
        return UiSubpage {
            title: t.pick("Mod não encontrado", "Mod not found").into(),
            subtitle: String::new(),
            breadcrumbs: Vec::new(),
            back_id: "dialog.close".into(),
            back_label: t.pick("Fechar", "Close").into(),
            fullscreen: false,
            sections: Vec::new(),
        };
    };

    let sid = safe_id(&m.id);
    let mut controls = vec![Control::Text {
        label: format!("{} · {}", m.name, if m.version.is_empty() { "—" } else { &m.version }),
        text: m
            .identification_note
            .clone()
            .unwrap_or_else(|| t.pick("Pacote gerenciado pelo PeliGames.", "Managed mod package.").into()),
    }];

    if let Some(ext_errs) = checks.and_then(|c| c["extender_errors"].as_array()) {
        for e in ext_errs.iter().filter(|e| e["mod_id"].as_str() == Some(mod_id)) {
            controls.push(Control::Text {
                label: format!("{}: {}", t.pick("Erro ao carregar", "Failed to load"), e["dll"].as_str().unwrap_or("")),
                text: e["message"].as_str().unwrap_or("").to_string(),
            });
        }
    }

    if m.installed && m.enabled {
        let wins = overrides.iter().filter(|(_, w, _)| w == mod_id).count();
        let loses = overrides.iter().filter(|(_, _, lost)| lost.iter().any(|l| l == mod_id)).count();
        if wins > 0 || loses > 0 {
            controls.push(Control::Text {
                label: t.pick("Arquivos que outros mods também mudam", "Files other mods also change").into(),
                text: format!(
                    "{}: {wins} · {}: {loses}",
                    t.pick("Arquivos em que este mod vale", "Files where this mod wins"),
                    t.pick("Arquivos em que outro mod vale", "Files where another mod wins")
                ),
            });
        }
    }

    let mut row_btns = Vec::new();
    if let (Some(dom), Some(mid)) = (&m.domain, m.mod_id) {
        row_btns.push(Control::Link {
            label: t.pick("Página do mod no Nexus", "Nexus mod page").into(),
            url: format!("https://www.nexusmods.com/{dom}/mods/{mid}"),
        });
    }
    if m.has_fomod {
        row_btns.push(Control::Button {
            id: format!("mods.reconfigure.{sid}"),
            label: t.pick("Mudar opções da instalação", "Change install options").into(),
            enabled: !game.running,
            danger: false,
            confirmation: None,
        });
    }
    row_btns.push(Control::Button {
        id: format!("mods.remove.{sid}"),
        label: t.pick("Remover mod", "Remove mod").into(),
        enabled: !game.running,
        danger: true,
        confirmation: Some(t.pick("Remover este mod e seus arquivos?", "Remove this mod and files?").into()),
    });
    controls.push(Control::Inline { controls: row_btns });

    let mut sections = vec![Section { title: String::new(), columns: false, controls }];
    if let Ok(req_val) = serde_json::to_value(&m.requirements) {
        let domain = effective_domain(game);
        sections.push(requirements_section(t, game, &req_val, &domain));
    }

    UiSubpage {
        title: m.name.clone(),
        subtitle: game.name.clone(),
        breadcrumbs: vec![
            Choice { value: "dialog.close".into(), label: "Mods".into() },
            Choice { value: String::new(), label: m.name.clone() },
        ],
        back_id: "dialog.close".into(),
        back_label: t.pick("Fechar", "Close").into(),
        fullscreen: false,
        sections,
    }
}

/// How many options of a group can be chosen, as the mod's installer defines it.
fn group_hint<'a>(t: &UiText, kind: &'a str) -> &'a str {
    match kind {
        "SelectExactlyOne" => t.pick("escolha uma", "pick one"),
        "SelectAtMostOne" => t.pick("no máximo uma", "pick at most one"),
        "SelectAtLeastOne" => t.pick("escolha pelo menos uma", "pick at least one"),
        "SelectAny" => t.pick("escolha quantas quiser", "pick any"),
        "SelectAll" => t.pick("todas são instaladas", "all are installed"),
        other => other,
    }
}

pub(crate) fn fomod_subpage(
    t: &UiText,
    rt: &tokio::runtime::Runtime,
    game: &GameView,
    draft: &FomodDraft,
) -> UiSubpage {
    let mut controls = Vec::new();
    let mut ready = !game.running;

    if let Ok(plan) = rt.block_on(api::plan_mod(
        &game.id,
        &draft.mod_id,
        Some(draft.selected.iter().cloned().collect()),
    )) {
        let m = game.mods.iter().find(|item| item.id == draft.mod_id);
        let is_installed = m.is_some_and(|x| x.installed);

        if let Some(fomod) = &plan.fomod {
            let total_steps = fomod.steps.len().max(1);
            let step_idx = draft.step.min(total_steps - 1);
            if let Some(step) = fomod.steps.get(step_idx) {
                controls.push(Control::Text {
                    label: format!("{} ({}/{total_steps})", fomod.name, step_idx + 1),
                    text: step.name.clone(),
                });
                for (gi, group) in step.groups.iter().enumerate() {
                    let exclusive = group.kind == "SelectExactlyOne" || group.kind == "SelectAtMostOne";
                    if exclusive {
                        let current = group
                            .options
                            .iter()
                            .find(|o| draft.selected.contains(&o.id) || (!draft.selection_initialized && o.selected))
                            .map(|o| o.id.clone())
                            .unwrap_or_default();
                        controls.push(Control::RadioGroup {
                            id: format!("mods.fomod.radio.{step_idx}.{gi}"),
                            label: format!("{} ({})", group.name, group_hint(t, &group.kind)),
                            value: current,
                            choices: group
                                .options
                                .iter()
                                .map(|o| RadioChoice {
                                    value: o.id.clone(),
                                    label: o.name.clone(),
                                    detail: o.description.clone(),
                                    enabled: o.kind != "NotUsable" && o.kind != "Required",
                                })
                                .collect(),
                            enabled: !game.running,
                        });
                    } else {
                        controls.push(Control::Text {
                            label: group.name.clone(),
                            text: group_hint(t, &group.kind).into(),
                        });
                        for opt in &group.options {
                            let checked = opt.kind != "NotUsable"
                                && (draft.selected.contains(&opt.id)
                                    || group.kind == "SelectAll"
                                    || opt.kind == "Required"
                                    || (!draft.selection_initialized && opt.selected));
                            controls.push(Control::Check {
                                id: format!("mods.fomod.opt.{}", safe_id(&opt.id)),
                                label: opt.name.clone(),
                                hint: opt.description.clone(),
                                checked,
                                enabled: !game.running && group.kind != "SelectAll" && opt.kind != "Required" && opt.kind != "NotUsable",
                            });
                        }
                    }
                }
            }
            let mut nav = Vec::new();
            if step_idx > 0 {
                nav.push(Control::Button {
                    id: "mods.fomod.prev".into(),
                    label: t.pick("Voltar", "Back").into(),
                    enabled: true,
                    danger: false,
                    confirmation: None,
                });
            }
            if step_idx + 1 < total_steps {
                nav.push(Control::Button {
                    id: "mods.fomod.next".into(),
                    label: t.pick("Avançar", "Next").into(),
                    enabled: true,
                    danger: false,
                    confirmation: None,
                });
            }
            controls.push(Control::Inline { controls: nav });
        }

        if !plan.originals.is_empty() && !is_installed {
            controls.push(Control::Check {
                id: format!("mods.replace_orig.{}", safe_id(&draft.mod_id)),
                label: t.pick("Este mod troca arquivos do próprio jogo", "This mod replaces the game's own files").into(),
                hint: t.pick(
                    "Marque para continuar. Os originais ficam guardados e voltam quando você desligar o mod.",
                    "Check to continue. The originals are kept and come back when you turn the mod off.",
                )
                .into(),
                checked: plan.replace_originals,
                enabled: !game.running,
            });
            if !plan.replace_originals {
                ready = false;
            }
        }
        if !plan.issues.is_empty() || !plan.missing.is_empty() {
            ready = false;
            for iss in &plan.issues {
                controls.push(Control::Text { label: String::new(), text: iss.clone() });
            }
        }
        controls.push(Control::Text {
            label: format!("{} {}", plan.files.len(), t.pick("arquivos serão instalados", "files will be installed")),
            text: plan.notes.join("\n"),
        });
        controls.push(Control::Button {
            id: "mods.fomod.apply.primary".into(),
            label: t.pick("Instalar", "Install").into(),
            enabled: ready,
            danger: false,
            confirmation: None,
        });
    }

    UiSubpage {
        title: format!("{} \"{}\"", t.pick("Opções de", "Options for"), draft.mod_name),
        subtitle: game.name.clone(),
        breadcrumbs: vec![
            Choice { value: "dialog.close".into(), label: "Mods".into() },
            Choice { value: String::new(), label: draft.mod_name.clone() },
        ],
        back_id: "dialog.close".into(),
        back_label: t.pick("Cancelar", "Cancel").into(),
        fullscreen: false,
        sections: vec![Section { title: String::new(), columns: false, controls }],
    }
}

pub(crate) fn manual_root_subpage(
    t: &UiText,
    rt: &tokio::runtime::Runtime,
    game: &GameView,
    mod_id: &str,
    source: &str,
) -> UiSubpage {
    let mut controls = vec![super::controls::text(t.pick(
        "O PeliGames não reconheceu a organização deste arquivo. Escolha a pasta de dentro dele que vai para o jogo.",
        "PeliGames didn't recognize how this file is organized. Choose the folder inside it that goes to the game.",
    )), Control::Input {
        id: "mods.manual.source".into(),
        label: t.pick("Nome da pasta (ex.: Data)", "Folder name (e.g. Data)").into(),
        placeholder: "Data".into(),
        value: source.to_string(),
        submit_label: t.pick("Instalar", "Install").into(),
        enabled: !game.running,
    }];
    if let Ok(layout) = rt.block_on(api::package_layout(&game.id, mod_id)) {
        if let Some(folders) = layout["folders"].as_array() {
            for f in folders.iter().take(16).filter_map(Value::as_str) {
                controls.push(Control::Row {
                    label: f.to_string(),
                    text: String::new(),
                    controls: vec![Control::Button {
                        id: format!("mods.manual.pick.{}", safe_id(f)),
                        label: t.pick("Usar esta", "Use this one").into(),
                        enabled: !game.running,
                        danger: false,
                        confirmation: None,
                    }],
                });
            }
        }
    }
    controls.push(Control::Button {
        id: format!("mods.manual.clear.{}", safe_id(mod_id)),
        label: t.pick("Esquecer a pasta escolhida", "Forget the chosen folder").into(),
        enabled: !game.running,
        danger: false,
        confirmation: None,
    });

    UiSubpage {
        title: t.pick("Escolher a pasta do mod", "Choose the mod folder").into(),
        subtitle: game.name.clone(),
        breadcrumbs: vec![
            Choice { value: "dialog.close".into(), label: "Mods".into() },
            Choice { value: String::new(), label: t.pick("Pasta do mod", "Mod folder").into() },
        ],
        back_id: "dialog.close".into(),
        back_label: t.pick("Cancelar", "Cancel").into(),
        fullscreen: false,
        sections: vec![Section { title: String::new(), columns: false, controls }],
    }
}

pub(crate) fn handle_action(
    svc: &mut Service,
    game_id: &str,
    id: &str,
    val: &str,
    t: &UiText,
) -> Result<Option<Value>, peligames_addon_kit::protocol::RpcError> {
    if let Some(sid) = id.strip_prefix("mods.install.") {
        if let Some(mid) = resolve_mod_id(svc, game_id, sid) {
            return super::install_sequence::start(svc, game_id, &mid, t);
        }
        return Ok(Some(json!({ "ok": true })));
    }
    if let Some(sid) = id.strip_prefix("mods.reconfigure.") {
        let Some(mid) = resolve_mod_id(svc, game_id, sid) else {
            return Ok(Some(json!({ "ok": true })));
        };
        let plan = svc.rt.block_on(api::plan_mod(game_id, &mid, None)).map_err(|e| rpc_err(&e))?;
        if plan.fomod.is_some() || !plan.originals.is_empty() {
            let mod_name = svc
                .rt
                .block_on(api::get_game(game_id))
                .ok()
                .flatten()
                .and_then(|g| g.mods.into_iter().find(|m| m.id == mid))
                .map(|m| m.name)
                .unwrap_or_else(|| mid.clone());
            let selected: BTreeSet<String> = plan.selection.into_iter().collect();
            svc.state.subpage = Some(Subpage::Fomod(FomodDraft {
                mod_id: mid,
                mod_name,
                step: 0,
                selected,
                selection_initialized: true,
            }));
        } else if !plan.issues.is_empty() {
            svc.state.subpage = Some(Subpage::ManualRoot {
                mod_id: mid,
                source: String::new(),
            });
            svc.state.note = Some(plan.issues.join(" · "));
        } else {
            svc.state.subpage = None;
            let game_id = game_id.to_owned();
            return super::deployment_job::start(svc, false, async move { api::install_mod(&game_id, &mid, None).await });
        }
        return Ok(Some(json!({ "ok": true })));
    }
    if id.starts_with("mods.fomod.radio.") {
        let parts: Vec<&str> = id.split('.').collect();
        if let (Some(step_idx), Some(grp_idx)) = (parts.get(3).and_then(|s| s.parse::<usize>().ok()), parts.get(4).and_then(|s| s.parse::<usize>().ok())) {
            if let Some(Subpage::Fomod(d)) = svc.state.subpage.clone() {
                if let Ok(plan) = svc.rt.block_on(api::plan_mod(game_id, &d.mod_id, None)) {
                    let group_opts: Vec<String> = plan
                        .fomod
                        .as_ref()
                        .and_then(|f| f.steps.get(step_idx))
                        .and_then(|s| s.groups.get(grp_idx))
                        .map(|g| g.options.iter().map(|o| o.id.clone()).collect())
                        .unwrap_or_default();
                    if let Some(Subpage::Fomod(cur)) = &mut svc.state.subpage {
                        for oid in &group_opts {
                            cur.selected.remove(oid);
                        }
                        if !val.is_empty() {
                            cur.selected.insert(val.to_string());
                        }
                        cur.selection_initialized = true;
                    }
                }
            }
        }
        return Ok(Some(json!({ "ok": true })));
    }
    if let Some(opt_sid) = id.strip_prefix("mods.fomod.opt.") {
        if let Some(Subpage::Fomod(d)) = svc.state.subpage.clone() {
            if let Ok(plan) = svc.rt.block_on(api::plan_mod(game_id, &d.mod_id, None)) {
                let real_id = plan.fomod.into_iter().flat_map(|f| f.steps).flat_map(|s| s.groups).flat_map(|g| g.options).find(|o| safe_id(&o.id) == opt_sid).map(|o| o.id).unwrap_or_else(|| opt_sid.to_string());
                if let Some(Subpage::Fomod(cur)) = &mut svc.state.subpage {
                    if val == "true" { cur.selected.insert(real_id); } else { cur.selected.remove(&real_id); }
                    cur.selection_initialized = true;
                }
            }
        }
        return Ok(Some(json!({ "ok": true })));
    }
    if id == "mods.fomod.next" {
        if let Some(Subpage::Fomod(d)) = &mut svc.state.subpage { d.step += 1; }
        return Ok(Some(json!({ "ok": true })));
    }
    if id == "mods.fomod.prev" {
        if let Some(Subpage::Fomod(d)) = &mut svc.state.subpage { d.step = d.step.saturating_sub(1); }
        return Ok(Some(json!({ "ok": true })));
    }
    if id == "mods.fomod.apply.primary" {
        if let Some(Subpage::Fomod(d)) = svc.state.subpage.clone() {
            let sel: Vec<String> = d.selected.into_iter().collect();
            let game_id = game_id.to_owned();
            return super::deployment_job::start(svc, true, async move {
                api::install_mod(&game_id, &d.mod_id, Some(sel)).await
            });
        }
        return Ok(Some(json!({ "ok": true })));
    }
    if let Some(sid) = id.strip_prefix("mods.replace_orig.") {
        if let Some(mid) = resolve_mod_id(svc, game_id, sid) {
            svc.rt.block_on(api::set_replace_originals(game_id, &mid, val == "true")).map_err(|e| rpc_err(&e))?;
        }
        return Ok(Some(json!({ "ok": true })));
    }
    if id == "mods.manual.source" {
        if let Some(Subpage::ManualRoot { mod_id, .. }) = svc.state.subpage.clone() {
            let game_id = game_id.to_owned();
            let folder = val.to_string();
            return super::deployment_job::start(svc, true, async move {
                api::set_manual_root(&game_id, &mod_id, folder, String::new()).await?;
                api::install_mod(&game_id, &mod_id, None).await
            });
        }
        return Ok(Some(json!({ "ok": true })));
    }
    if let Some(fsid) = id.strip_prefix("mods.manual.pick.") {
        if let Some(Subpage::ManualRoot { mod_id, .. }) = svc.state.subpage.clone() {
            let real_folder = svc.rt.block_on(api::package_layout(game_id, &mod_id)).ok().and_then(|l| l["folders"].as_array().and_then(|a| a.iter().filter_map(Value::as_str).find(|f| safe_id(f) == fsid).map(str::to_string))).unwrap_or_else(|| fsid.to_string());
            let game_id = game_id.to_owned();
            let folder = real_folder;
            return super::deployment_job::start(svc, true, async move {
                api::set_manual_root(&game_id, &mod_id, folder, String::new()).await?;
                api::install_mod(&game_id, &mod_id, None).await
            });
        }
        return Ok(Some(json!({ "ok": true })));
    }
    if let Some(sid) = id.strip_prefix("mods.manual.clear.") {
        if let Some(mid) = resolve_mod_id(svc, game_id, sid) {
            let game_id = game_id.to_owned();
            return super::deployment_job::start(svc, false, async move {
                api::set_manual_root(&game_id, &mid, String::new(), String::new()).await
            });
        }
        return Ok(Some(json!({ "ok": true })));
    }
    Ok(None)
}
