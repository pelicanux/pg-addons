//! Game folder checks (unwanted files, script extenders, BSA redirection) & game-specific external tools.
use crate::commands::api::{self, GameView};
use crate::native::{controls::button, install_sequence, rpc_err, safe_id, state::Subpage, Service, UiText};
use peligames_addon_kit::native_ui::{Control, Section, StatusTone};
use serde_json::{json, Value};
use std::{future::Future, path::Path};

const SHOW_ALL: &str = "checks.show_all";

/// The check that most likely keeps the installed mods from working. A possible conflict
/// with a loose file is only listed: it is not known to break anything.
pub(crate) fn warning(t: &UiText, game: &GameView, checks: Option<&Value>) -> Option<Control> {
    if game.mods.is_empty() {
        return None;
    }
    let checks = checks?;
    let list = |field: &str| checks[field].as_array().map_or(&[][..], Vec::as_slice);
    let rank = |check: &Value| match check["kind"].as_str()? {
        "missing_loader" => Some(0),
        "missing_extender" => Some(1),
        "missing_download" | "missing_nexus_download" if check["recommended"] == true => Some(3),
        "missing_download" | "missing_nexus_download" => Some(4),
        "large_address" => Some(5),
        "legacy_extender" => Some(6),
        _ => None,
    };
    let errors = list("extender_errors").len();
    let first = list("checks")
        .iter()
        .filter_map(|check| Some((rank(check)?, check)))
        .min_by_key(|(rank, _)| *rank)
        .filter(|(rank, _)| errors == 0 || *rank < 2)
        .map(|(_, check)| check);
    let (tone, title, subtitle, mut actions) = match first {
        Some(check) => {
            let (tone, title, subtitle) = explain(t, check);
            (tone, title, subtitle, buttons(t, game, check))
        }
        None if errors > 0 => (
            StatusTone::Danger,
            t.pick("Alguns plugins do script extender não carregaram", "Some script extender plugins failed to load").into(),
            t.pick("A lista em Avançado mostra quais e por quê.", "The list in Advanced shows which ones and why."),
            Vec::new(),
        ),
        None => return None,
    };
    let total = errors + list("checks").iter().filter(|check| check["hidden"] != true).count();
    if total > 1 || actions.is_empty() {
        actions.push(button(SHOW_ALL, &format!("{} ({total})", t.pick("Ver tudo", "See all")), true));
    }
    Some(Control::StatusCard {
        icon: "runner-warning".into(),
        tone,
        title,
        subtitle: subtitle.into(),
        body: Vec::new(),
        actions,
    })
}

/// How serious a check is, what is wrong and what it means for the mods.
fn explain<'a>(t: &UiText, check: &Value) -> (StatusTone, String, &'a str) {
    let path = check["path"].as_str().unwrap_or_default();
    let name = check["detail"].as_str().and_then(|detail| detail.split(" · ").next()).filter(|name| !name.is_empty());
    match check["kind"].as_str().unwrap_or_default() {
        "missing_loader" => (
            StatusTone::Danger,
            format!("{} {path}", t.pick("Falta o", "Missing")),
            t.pick("Sem ele os mods não carregam.", "Mods don't load without it."),
        ),
        "missing_extender" => (
            StatusTone::Danger,
            format!("{} {}", t.pick("Falta o", "Missing"), name.unwrap_or(path)),
            t.pick("Os mods que dependem dele não funcionam.", "Mods that depend on it don't work."),
        ),
        "missing_download" | "missing_nexus_download" => (
            StatusTone::Accent,
            format!("{path} {}", t.pick("não está instalado", "is not installed")),
            t.pick("Alguns mods deste jogo precisam dele.", "Some mods for this game need it."),
        ),
        "large_address" => (
            StatusTone::Accent,
            t.pick("O jogo está limitado a pouca memória", "The game is limited to little memory").into(),
            t.pick("O patch de 4 GB evita travamentos com muitos mods.", "The 4 GB patch avoids crashes with many mods."),
        ),
        _ => (
            StatusTone::Accent,
            t.pick("O script extender está desatualizado", "The script extender is outdated").into(),
            t.pick("A página dele tem a versão nova.", "Its page has the new version."),
        ),
    }
}

/// The line of a check in the complete list.
fn describe(t: &UiText, check: &Value) -> String {
    let detail = check["detail"].as_str().unwrap_or_default();
    match check["kind"].as_str().unwrap_or_default() {
        "unwanted_file" if check["hidden"] == true => t.pick("Deixado de lado.", "Set aside.").into(),
        "unwanted_file" => t.pick("Possível conflito com mods.", "Possible conflict with mods.").into(),
        "missing_loader" => format!("{} {detail}", t.pick("Falta o carregador de mods:", "Missing mod loader:")),
        "missing_extender" => format!("{} {detail}", t.pick("Falta o script extender:", "Missing script extender:")),
        "missing_download" | "missing_nexus_download" => {
            let recommended = if check["recommended"] == true { t.pick(" (recomendado)", " (recommended)") } else { "" };
            format!("{} {detail}{recommended}", t.pick("Não instalado:", "Not installed:"))
        }
        _ => {
            let (_, title, meaning) = explain(t, check);
            format!("{title}. {meaning}")
        }
    }
}

/// What can be done about one check.
fn buttons(t: &UiText, game: &GameView, check: &Value) -> Vec<Control> {
    let kind = check["kind"].as_str().unwrap_or_default();
    let path = check["path"].as_str().unwrap_or_default();
    let sid = safe_id(path);
    let download = t.pick("Baixar", "Download");
    let install = t.pick("Baixar e instalar", "Download and install");
    let mut buttons = Vec::new();
    match kind {
        "unwanted_file" => {
            let hidden = check["hidden"] == true;
            buttons.push(Control::Info {
                id: format!("checks.aside.info.{sid}"),
                text: if hidden {
                    t.pick(
                        "O arquivo foi movido para fora da pasta do jogo. Restaurar o devolve.",
                        "The file was moved out of the game folder. Restore puts it back.",
                    )
                } else {
                    t.pick(
                        "Este arquivo pode conflitar com mods. Deixá-lo de lado é reversível.",
                        "This file may conflict with mods. Setting it aside is reversible.",
                    )
                }
                .into(),
            });
            buttons.push(button(
                &format!("checks.aside.{}.{sid}", if hidden { "0" } else { "1" }),
                if hidden { t.pick("Restaurar", "Restore") } else { t.pick("Colocar de lado", "Set aside") },
                !game.running,
            ));
        }
        "missing_loader" => buttons.push(button("checks.dl_default", install, !game.running)),
        "missing_download" => buttons.push(button(&format!("checks.dl_loader.{sid}"), install, !game.running)),
        _ => {}
    }
    if let Some(url) = check["url"].as_str().filter(|url| url.starts_with("https://")) {
        if matches!(kind, "missing_extender" | "missing_nexus_download") {
            buttons.push(button(&format!("checks.nexus.{sid}"), download, !game.running));
        }
        buttons.push(Control::Link { label: t.pick("Ver página", "Open page").into(), url: url.into() });
    }
    buttons
}

pub(crate) fn sections(t: &UiText, game: &GameView, checks: Option<&Value>) -> Vec<Section> {
    let mut out = Vec::new();
    if let Some(extras) = checks {
        let mut ctrl = Vec::new();
        for check in extras["checks"].as_array().into_iter().flatten() {
            ctrl.push(Control::Row {
                label: check["path"].as_str().unwrap_or_default().into(),
                text: describe(t, check),
                controls: buttons(t, game, check),
            });
        }

        let ext_errs = extras["extender_errors"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        if !ext_errs.is_empty() {
            for e in &ext_errs {
                ctrl.push(Control::Text {
                    label: format!(
                        "{} · {}",
                        e["dll"].as_str().unwrap_or("DLL"),
                        e["mod_name"].as_str().unwrap_or(t.pick("Fora do PeliGames", "Outside PeliGames"))
                    ),
                    text: e["message"].as_str().unwrap_or("").to_string(),
                });
            }
            let first_log = ext_errs[0]["log"].as_str().unwrap_or("").to_string();
            ctrl.push(Control::Inline {
                controls: vec![
                    Control::Button {
                        id: format!("checks.open_log.{}", safe_id(&first_log)),
                        label: t.pick("Abrir o log dele", "Open its log").into(),
                        enabled: !first_log.is_empty(),
                        danger: false,
                        confirmation: None,
                    },
                    Control::Button {
                        id: "checks.ignore_ext".into(),
                        label: t.pick("Ignorar avisos", "Ignore warnings").into(),
                        enabled: true,
                        danger: false,
                        confirmation: None,
                    },
                ],
            });
        }

        if let Some(redir) = extras["redirection"].as_bool() {
            ctrl.push(Control::Inline {
                controls: vec![
                    Control::Check {
                        id: "checks.bsa_redir".into(),
                        label: t.pick("Arquivos dos mods valem mais que os do jogo", "Mod files win over the game's").into(),
                        hint: String::new(),
                        enabled: !game.running,
                        checked: redir,
                    },
                    Control::Info {
                        id: "checks.bsa_redir.info".into(),
                        text: t.pick(
                            "Redirecionamento de BSA (Archive Invalidation): faz o jogo usar os arquivos soltos dos mods no lugar dos que estão nos BSA. Deixe ligado, a menos que um mod peça o contrário.",
                            "BSA redirection (Archive Invalidation): the game uses loose mod files instead of the ones in its BSA archives. Keep it on unless a mod says otherwise.",
                        ).into(),
                    },
                ],
            });
        }

        if !ctrl.is_empty() {
            out.push(Section {
                title: t.pick("Verificações do jogo", "Game checks").into(),
                columns: false,
                controls: ctrl,
            });
        }
    }

    if !game.game_tools.is_empty() {
        let buttons = game
            .game_tools
            .iter()
            .map(|name| Control::Row {
                label: name.clone(),
                text: String::new(),
                controls: vec![Control::ToolButton {
                    id: format!("checks.tool.{}", safe_id(name)),
                    icon: "menu-settings".into(),
                    label: t.pick("Abrir", "Open").into(),
                    active: false,
                    enabled: !game.running,
                }],
            })
            .collect();
        out.push(Section {
            title: t.pick("Programas deste jogo", "Programs for this game").into(),
            columns: false,
            controls: buttons,
        });
    }

    out
}

pub(crate) fn handle_action(
    svc: &mut Service,
    game_id: &str,
    id: &str,
    val: &str,
    t: &UiText,
) -> Result<Option<Value>, peligames_addon_kit::protocol::RpcError> {
    if id == SHOW_ALL {
        svc.state.pending_select_category = Some(crate::native::advanced_tab::ID.into());
        return Ok(Some(json!({ "ok": true })));
    }
    if id == "checks.bsa_redir" {
        svc.rt
            .block_on(api::set_bsa_redirection(game_id, val == "true"))
            .map_err(|e| rpc_err(&e))?;
        return Ok(Some(json!({ "ok": true })));
    }
    if id == "checks.ignore_ext" {
        svc.rt
            .block_on(api::ignore_extender_errors(game_id))
            .map_err(|e| rpc_err(&e))?;
        return Ok(Some(json!({ "ok": true })));
    }
    if id == "checks.dl_default" {
        return install_sequence::bring_and_start(svc, game_id, t, download_loader(game_id, None));
    }
    if let Some(sid) = id.strip_prefix("checks.dl_loader.") {
        let name = find_check_path(svc, game_id, sid);
        return install_sequence::bring_and_start(svc, game_id, t, download_loader(game_id, name));
    }
    if let Some(rest) = id.strip_prefix("checks.aside.") {
        if let Some((flag, sid)) = rest.split_once('.') {
            if let Some(path) = find_check_path(svc, game_id, sid) {
                svc.rt
                    .block_on(api::set_game_file_aside(game_id, &path, flag == "1"))
                    .map_err(|e| rpc_err(&e))?;
            }
        }
        return Ok(Some(json!({ "ok": true })));
    }
    if let Some(sid) = id.strip_prefix("checks.open_log.") {
        if let Ok(extras) = svc.rt.block_on(api::game_checks(game_id)) {
            if let Some(log_path) = extras["extender_errors"]
                .as_array()
                .and_then(|errors| {
                    errors.iter().filter_map(|error| error["log"].as_str()).find(|path| safe_id(path) == sid)
                })
            {
                api::open_file(Path::new(log_path)).map_err(|e| rpc_err(&e))?;
            }
        }
        return Ok(Some(json!({ "ok": true })));
    }
    if let Some(sid) = id.strip_prefix("checks.nexus.") {
        let checks = svc
            .rt
            .block_on(api::game_checks(game_id))
            .map_err(|e| rpc_err(&e))?;
        let check = checks["checks"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|check| {
                matches!(
                    check["kind"].as_str(),
                    Some("missing_extender" | "missing_nexus_download")
                ) && check["path"]
                    .as_str()
                    .is_some_and(|path| safe_id(path) == sid)
            })
            .ok_or_else(|| rpc_err("Requisito não encontrado."))?;
        let url = check["url"]
            .as_str()
            .filter(|url| url.starts_with("https://"))
            .ok_or_else(|| rpc_err("Link do requisito indisponível."))?;
        let path = check["path"].as_str().unwrap_or_default();
        let notes = check["detail"].as_str().unwrap_or_default();
        let game = svc
            .rt
            .block_on(api::get_game(game_id))
            .map_err(|e| rpc_err(&e))?
            .ok_or_else(|| rpc_err("Jogo não encontrado."))?;
        svc.state.subpage = Some(Subpage::DownloadRequirements {
            title: path.into(),
            domain: super::super::catalog::browse::effective_domain(&game),
            mod_id: 0,
            requirements: json!({"complete": true, "items": [{
                "name": notes.split(" · ").next().filter(|name| !name.is_empty()).unwrap_or(path),
                "kind": "nexus", "url": url, "notes": notes,
            }]}),
        });
        return Ok(Some(json!({"ok": true})));
    }
    if let Some(sid) = id.strip_prefix("checks.tool.") {
        if let Some(g) = svc
            .rt
            .block_on(api::get_game(game_id))
            .map_err(|e| rpc_err(&e))?
        {
            if let Some(tool) = g.game_tools.into_iter().find(|n| safe_id(n) == sid) {
                svc.rt
                    .block_on(api::open_game_tool(game_id, &tool))
                    .map_err(|e| rpc_err(&e))?;
            }
        }
        return Ok(Some(json!({ "ok": true })));
    }
    Ok(None)
}

fn find_check_path(svc: &Service, game_id: &str, sid: &str) -> Option<String> {
    let extras = svc.rt.block_on(api::game_checks(game_id)).ok()?;
    extras["checks"].as_array()?.iter().find_map(|c| {
        c["path"]
            .as_str()
            .filter(|p| safe_id(p) == sid)
            .map(str::to_string)
    })
}

fn download_loader(game_id: &str, name: Option<String>) -> impl Future<Output = Result<(), String>> + Send + 'static {
    let game_id = game_id.to_owned();
    async move { api::download_loader(&game_id, name).await }
}
