//! `Avançado` category: how files reach the game, how it starts, its checks, tools and logs.
use super::{
    controls::{self, button, row, section, text},
    dialogs::game_checks,
    rpc_err, Service, UiState, UiText,
};
use crate::commands::api::{self, GameView};
use crate::commands::nexus_deploy_methods::Method;
use peligames_addon_kit::{
    native_ui::{Category, Control, RadioChoice, Section},
    protocol::RpcError,
};
use serde_json::{json, Value};

pub(super) const ID: &str = "diagnostics";
const METHODS: [(Method, &str); 4] = [
    (Method::Copy, "copy"),
    (Method::Symlink, "symlink"),
    (Method::Hardlink, "hardlink"),
    (Method::Vfs, "vfs"),
];

/// A way to put the mods in the game, whether it works here and why not.
pub(super) type MethodOption = (Method, bool, String);

pub(super) fn category(
    t: &UiText,
    state: &UiState,
    game: &GameView,
    methods: &[MethodOption],
    launch: Option<&Value>,
    checks: Option<&Value>,
) -> Category {
    let mut sections = Vec::new();
    if !methods.is_empty() {
        sections.push(method_section(t, game, methods));
    }
    sections.extend(launch.map(|launch| launch_section(t, game, launch)));
    sections.extend(game_checks::sections(t, game, checks));
    sections.push(diagnosis(t, state, game));
    controls::category(
        ID,
        t.pick("Avançado", "Advanced"),
        "sliders",
        t.pick("Só mexa aqui se algo não estiver funcionando.", "Only change this if something isn't working."),
        sections,
    )
}

fn method_section(t: &UiText, game: &GameView, methods: &[MethodOption]) -> Section {
    let value = |method: Method| METHODS.iter().find(|(known, _)| *known == method).map_or("copy", |(_, value)| *value);
    let choices = methods
        .iter()
        .map(|(method, available, reason)| RadioChoice {
            value: value(*method).into(),
            label: match method {
                Method::Copy => t.pick("Copiar", "Copy"),
                Method::Symlink => t.pick("Atalho", "Symlink"),
                Method::Hardlink => t.pick("Vínculo direto", "Hard link"),
                Method::Vfs => t.pick("Pasta virtual", "Virtual folder"),
            }
            .into(),
            detail: if *available { String::new() } else { reason.clone() },
            enabled: *available,
        })
        .collect();
    let meaning = match game.deploy_method {
        Method::Copy => t.pick(
            "Copia os arquivos dos mods para a pasta do jogo. É o padrão e funciona em todos os jogos.",
            "Copies the mod files to the game folder. This is the default and works in every game.",
        ),
        Method::Symlink => t.pick(
            "Põe atalhos na pasta do jogo. Não ocupa espaço a mais, mas alguns jogos não aceitam.",
            "Puts symlinks in the game folder. Uses no extra space, but some games don't accept it.",
        ),
        Method::Hardlink => t.pick(
            "Liga os arquivos à pasta do jogo sem ocupar espaço a mais. Mods e jogo ficam no mesmo disco.",
            "Links the files to the game folder without extra space. Mods and game stay on the same disk.",
        ),
        Method::Vfs => t.pick(
            "Os mods não tocam na pasta do jogo. Só funciona por Abrir com mods.",
            "The mods never touch the game folder. Only works through Play with mods.",
        ),
    };
    section(
        t.pick("Como os mods entram no jogo", "How mods get into the game"),
        vec![
            Control::SegmentedOptions {
                id: "diag.deploy_method".into(),
                value: value(game.deploy_method).into(),
                choices,
                enabled: !game.running,
            },
            text(meaning),
        ],
    )
}

/// `launch` is the answer of `api::get_launch_options`.
fn launch_section(t: &UiText, game: &GameView, launch: &Value) -> Section {
    let automatic = launch["automatic"].as_str().filter(|options| !options.is_empty());
    let mut controls = vec![Control::Input {
        id: "diag.launch_opts".into(),
        label: String::new(),
        placeholder: automatic.unwrap_or("-windowed").into(),
        value: launch["effective"].as_str().unwrap_or_default().into(),
        submit_label: t.pick("Salvar", "Save").into(),
        enabled: !game.running,
    }];
    if launch["customized"] == true {
        controls.push(row(
            t.pick("Você mudou estas opções", "You changed these options"),
            &format!(
                "{}: {}",
                t.pick("Automático", "Automatic"),
                automatic.unwrap_or(t.pick("nenhuma opção", "no options"))
            ),
            vec![button(
                "diag.launch_auto",
                t.pick("Voltar ao automático", "Back to automatic"),
                !game.running,
            )],
        ));
    } else {
        controls.push(text(t.pick(
            "Automático: o PeliGames já usa o que os mods deste jogo precisam.",
            "Automatic: PeliGames already uses what this game's mods need.",
        )));
    }
    section(t.pick("Opções ao abrir com mods", "Options when playing with mods"), controls)
}

fn diagnosis(t: &UiText, state: &UiState, game: &GameView) -> Section {
    let mut controls = vec![
        row(
            "Logs",
            t.pick("O que o jogo e o carregador de mods registraram.", "What the game and the mod loader recorded."),
            vec![button("logs.open", t.pick("Ver logs", "View logs"), true)],
        ),
        row(
            t.pick("Pasta dos mods", "Mods folder"),
            t.pick("Onde os mods ficam dentro do jogo.", "Where the mods live inside the game."),
            vec![button("mods.tile.folder", t.pick("Abrir", "Open"), game.mods_dir.is_some())],
        ),
        row(
            t.pick("Relatório para pedir ajuda", "Report to ask for help"),
            t.pick(
                "Junta os dados deste jogo em um arquivo, com informações pessoais filtradas. Nada é enviado.",
                "Gathers this game's data in a file, with personal details filtered out. Nothing is sent.",
            ),
            vec![button("diag.export_report", t.pick("Salvar relatório", "Save report"), true)],
        ),
    ];
    if let Some(path) = &state.last_report_path {
        controls.push(Control::Path { label: t.pick("Relatório salvo em", "Report saved to").into(), path: path.into() });
    }
    section(t.pick("Diagnóstico", "Diagnosis"), controls)
}

pub(super) fn handle_action(
    svc: &mut Service,
    game_id: &str,
    id: &str,
    val: &str,
    t: &UiText,
) -> Result<Option<Value>, RpcError> {
    match id {
        "diag.deploy_method" => {
            let (method, _) = METHODS
                .into_iter()
                .find(|(_, value)| *value == val)
                .ok_or_else(|| rpc_err(t.pick("Opção inválida.", "Invalid option.")))?;
            svc.rt.block_on(api::set_deploy_method(game_id, method)).map_err(|e| rpc_err(&e))?;
        }
        "diag.launch_opts" | "diag.launch_auto" => {
            let options = Some(val.trim()).filter(|options| id == "diag.launch_opts" && !options.is_empty());
            svc.rt
                .block_on(api::save_launch_options(game_id, options.map(str::to_owned)))
                .map_err(|e| rpc_err(&e))?;
            svc.state.note = Some(t.pick("Opções salvas.", "Options saved.").into());
        }
        "diag.export_report" => {
            let path = svc
                .rt
                .block_on(api::export_report(game_id, "Nexus diagnostic export"))
                .map_err(|e| rpc_err(&e))?;
            svc.state.last_report_path = Some(path.to_string_lossy().into_owned());
        }
        _ => return Ok(None),
    }
    Ok(Some(json!({ "ok": true })))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game(method: &str, running: bool) -> GameView {
        serde_json::from_value(json!({
            "id": "valheim", "name": "Valheim", "directory": "/fixture/game", "platform": "native",
            "compat_data": "", "proton": "", "nexus_domain": "valheim", "adapter": "deployment",
            "running": running, "deploy_method": method, "load_order_kind": "", "saves_supported": false,
            "game_tools": [], "mods": [], "detected_mods": [], "frameworks": [],
        }))
        .unwrap()
    }

    #[test]
    fn a_method_that_does_not_work_here_is_locked_and_says_why() {
        let t = UiText::from_lang("pt-BR");
        let methods = [(Method::Copy, true, String::new()), (Method::Vfs, false, "Requer fuse-overlayfs.".into())];
        let page = serde_json::to_value(method_section(&t, &game("vfs", false), &methods)).unwrap();
        let options = &page["controls"][0];
        assert_eq!((&options["kind"], &options["value"]), (&json!("segmented-options"), &json!("vfs")));
        assert_eq!(options["choices"][0]["enabled"], true);
        assert_eq!(
            (&options["choices"][1]["enabled"], &options["choices"][1]["detail"]),
            (&json!(false), &json!("Requer fuse-overlayfs."))
        );
        assert!(page.to_string().contains("Só funciona por Abrir com mods."));
    }

    #[test]
    fn only_changed_options_offer_the_way_back() {
        let t = UiText::from_lang("pt-BR");
        let shown = |launch: Value| serde_json::to_string(&launch_section(&t, &game("copy", false), &launch)).unwrap();
        let automatic = shown(json!({ "automatic": "\"-logFile\" \"-\"", "effective": "\"-logFile\" \"-\"", "customized": false }));
        assert!(!automatic.contains("diag.launch_auto"));
        let changed = shown(json!({ "automatic": "", "effective": "\"-windowed\"", "customized": true }));
        assert!(changed.contains("diag.launch_auto") && changed.contains("nenhuma opção"));
    }

    #[test]
    fn checks_tools_and_one_way_to_the_logs_are_here() {
        let t = UiText::from_lang("pt-BR");
        let mut game = game("copy", false);
        game.game_tools = vec!["FNVEdit".into()];
        let checks = json!({ "redirection": false, "checks": [{ "kind": "unwanted_file", "path": "Data/old.esp" }] });
        let page = category(&t, &UiState::default(), &game, &[], None, Some(&checks));
        let page = serde_json::to_string(&page).unwrap();
        for expected in ["checks.aside.1.Data_old.esp", "checks.bsa_redir", "FNVEdit", "logs.open", "mods.tile.folder"] {
            assert!(page.contains(expected), "{expected}");
        }
        assert_eq!(page.matches("\"logs.").count(), 1);
    }
}
