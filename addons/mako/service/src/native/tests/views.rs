//! What each state shows.
use super::{enabled_tabs, hides, shows, Host};
use peligames_mako::Failure;
use serde_json::{json, Value};
use std::{collections::BTreeMap, fs};

#[test]
fn catalogs_have_the_same_keys_and_explain_every_failure() {
    let load = |source| serde_json::from_str::<BTreeMap<String, String>>(source).unwrap();
    let portuguese = load(include_str!("../../../../ui/locales/pt-BR.json"));
    let english = load(include_str!("../../../../ui/locales/en.json"));
    assert!(portuguese.keys().eq(english.keys()));
    for (key, text) in portuguese.iter().chain(&english) {
        assert!(!text.trim().is_empty(), "{key}");
    }
    for failure in Failure::ALL {
        assert!(portuguese.contains_key(failure.code()), "{failure:?}");
    }
    for (key, text) in &portuguese {
        let placeholders = |text: &str| text.matches('{').count();
        assert_eq!(placeholders(text), placeholders(&english[key]), "{key}");
    }
}

#[test]
fn outside_a_game_only_the_component_is_managed() {
    let mut host = Host::new();
    host.context = json!({"language": "pt-BR", "directory": null, "native_game": false});
    let view = host.view();
    assert_eq!(enabled_tabs(&view), ["management"]);
    assert_eq!(view.categories.len(), 1);
    shows(&view, "management", &["runtime.download.primary", "Baixar"]);
    host.files.runtime();
    let view = host.view();
    shows(
        &view,
        "management",
        &["Instalado", "5.0.0", "runtime.remove"],
    );
    hides(&view, "management", &["runtime.download.primary"]);
}

#[test]
fn a_known_newer_version_is_offered_only_when_it_works_here() {
    let host = Host::downloaded();
    let root = host.files.0.join("mako");
    let known = |version: &str| {
        let url = peligames_mako::release("mako").unwrap().1;
        let release = json!({"version": version, "url": url.replace("5.0.0", version)});
        let cache = json!({"checked": 0, "release": release});
        fs::write(root.join("release.json"), cache.to_string()).unwrap();
        host.view()
    };
    let view = known("5.1.0");
    let update = [
        "Atualização disponível",
        "Atualizar para 5.1.0",
        "runtime.download.primary",
    ];
    shows(&view, "management", &update);
    let view = known("6.0.0");
    shows(
        &view,
        "management",
        &["A versão 6.0.0 pede um PeliGames mais novo."],
    );
    hides(&view, "management", &["runtime.download.primary"]);
}

#[test]
fn an_older_version_is_kept_for_games_and_removed_alone() {
    let mut host = Host::downloaded();
    let versions = host.files.0.join("mako/versions");
    for file in [
        "bin/mako-launch",
        "bin/mako-cli",
        "lib/libmako-render.so",
        "lib32/libmako-render.so",
    ] {
        let copy = versions.join("4.6.0").join(file);
        fs::create_dir_all(copy.parent().unwrap()).unwrap();
        fs::copy(versions.join("5.0.0").join(file), copy).unwrap();
    }
    let layer = "share/mako-render/vulkan/implicit_layer.d";
    fs::create_dir_all(versions.join("4.6.0").join(layer)).unwrap();
    let layer = format!("{layer}/VkLayer_MAKO_render.json");
    fs::copy(
        versions.join("5.0.0").join(&layer),
        versions.join("4.6.0").join(&layer),
    )
    .unwrap();
    host.act("game.enabled", "true").unwrap();
    shows(&host.view(), "advanced", &["advanced.version", "4.6.0"]);
    // Version 4 always needs the DLL, and has a single model.
    host.act("advanced.version", "4.6.0").unwrap();
    let dll = host.files.dll();
    host.act("advanced.dll", dll.to_str().unwrap()).unwrap();
    assert_eq!(host.saved().runtime_version, "4.6.0");
    let view = host.view();
    hides(&view, "advanced", &["advanced.model"]);
    hides(&view, "game", &["game.mode"]);
    shows(
        &view,
        "management",
        &["Versões guardadas", "Em uso por um jogo"],
    );
    host.act("game.enabled", "false").unwrap();
    host.act("runtime.version.remove:4.6.0", "").unwrap();
    assert!(!versions.join("4.6.0").exists());
    assert!(versions.join("5.0.0").exists());
    hides(&host.view(), "management", &["Versões guardadas"]);
}

#[test]
fn before_the_download_only_manage_opens() {
    let host = Host::new();
    let view = host.view();
    let ids: Vec<_> = view.categories.iter().map(|tab| tab.id.as_str()).collect();
    assert_eq!(ids, ["game", "advanced", "usage", "reset", "management"]);
    assert_eq!(enabled_tabs(&view), ["management"]);
    shows(&view, "game", &["Baixe o MAKO em Gerenciar primeiro."]);
}

#[test]
fn a_game_that_is_off_shows_one_decision() {
    let mut host = Host::downloaded();
    let view = host.view();
    assert_eq!(enabled_tabs(&view), ["game", "usage", "management"]);
    shows(&view, "game", &["game.enabled"]);
    hides(
        &view,
        "game",
        &["game.multiplier", "game.mode", "StatusCard", "AccentNote"],
    );
    shows(&view, "usage", &["pelirun", "Vulkan"]);
    host.context["launch"]["competing"] = json!(["AFMF"]);
    shows(&host.view(), "game", &["outro gerador de quadros"]);
}

#[test]
fn turning_on_shows_two_choices_and_opens_the_other_tabs() {
    let mut host = Host::enabled();
    assert_eq!(host.selection()["enabled"], true);
    let view = host.view();
    assert_eq!(
        enabled_tabs(&view),
        ["game", "advanced", "usage", "reset", "management"]
    );
    shows(&view, "game", &["game.multiplier", "game.mode"]);
    hides(&view, "game", &["Lossless", "game.resume"]);
    hides(
        &view,
        "advanced",
        &[
            "advanced.dll",
            "advanced.target",
            "advanced.factor",
            "advanced.gpu",
            "advanced.version",
        ],
    );
    shows(&view, "management", &["desligue-o antes nos jogos"]);
    hides(&view, "management", &["\"runtime.remove\""]);
    host.act("game.enabled", "false").unwrap();
    assert_eq!(host.selection()["enabled"], false);
    shows(&host.view(), "management", &["\"runtime.remove\""]);
    host.act("runtime.remove", "").unwrap();
    assert_eq!(enabled_tabs(&host.view()), ["management"]);
}

#[test]
fn one_reason_at_a_time_blocks_turning_on() {
    let mut host = Host::downloaded();
    let game = host.files.0.join("game");
    host.context["launch"]["options"] = json!(["hdr", "obs_capture"]);
    fs::write(
        game.join("OptiScaler.ini"),
        "[FrameGen]\nEnabled=true\nFGType=optifg\n",
    )
    .unwrap();
    let view = host.view();
    shows(
        &view,
        "game",
        &["HDR e Captura de jogo pelo OBS", "\"enabled\":false"],
    );
    hides(&view, "game", &["OptiScaler"]);
    let error = host.act("game.enabled", "true").unwrap_err();
    assert!(error.contains("Desligue HDR"), "{error}");
    host.context["launch"]["directory"] = Value::Null;
    shows(
        &host.view(),
        "game",
        &["Não achei a pasta do jogo", "game.recheck"],
    );
    host.context["launch"]["supported"] = false.into();
    let view = host.view();
    shows(&view, "game", &["não permite salvar"]);
    hides(&view, "game", &["game.enabled"]);
}

#[test]
fn a_flatpak_launcher_is_refused_and_can_only_be_turned_off() {
    let mut host = Host::downloaded();
    host.context["launch"]["flatpak"] = true.into();
    let refusal = "não funciona em launcher Flatpak";
    let view = host.view();
    assert_eq!(enabled_tabs(&view), ["game", "usage", "management"]);
    shows(
        &view,
        "game",
        &[refusal, "\"enabled\":false,\"checked\":false"],
    );
    let error = host.act("game.enabled", "true").unwrap_err();
    assert!(error.contains(refusal), "{error}");
    assert!(host.selection().is_null());

    // Turned on by a version that still accepted these launchers.
    host.context["launch"]["flatpak"] = false.into();
    host.act("game.enabled", "true").unwrap();
    host.context["launch"]["flatpak"] = true.into();
    let view = host.view();
    shows(
        &view,
        "game",
        &[
            refusal,
            "\"enabled\":true,\"checked\":true",
            "abre sem o MAKO",
        ],
    );
    hides(&view, "game", &["game.multiplier"]);
    assert_eq!(
        enabled_tabs(&view),
        ["game", "usage", "reset", "management"]
    );
    host.context["running"] = true.into();
    let view = host.view();
    shows(
        &view,
        "game",
        &[refusal, "\"enabled\":false,\"checked\":true"],
    );
    hides(&view, "game", &["Jogo aberto"]);
    host.context["running"] = false.into();
    host.act("game.enabled", "false").unwrap();
    assert_eq!(host.selection()["enabled"], false);
    shows(&host.view(), "management", &["\"runtime.remove\""]);
}

#[test]
fn a_game_that_is_on_survives_the_removal_of_its_runtime() {
    let mut host = Host::enabled();
    fs::remove_dir_all(host.files.0.join("mako/versions/5.0.0")).unwrap();
    let view = host.view();
    shows(&view, "game", &["Falta o MAKO baixado", "game.manage"]);
    host.act("game.manage", "").unwrap();
    assert_eq!(host.view().select_category.as_deref(), Some("management"));
    host.act("game.enabled", "false").unwrap();
    assert_eq!(enabled_tabs(&host.view()), ["management"]);
}

#[test]
fn the_overview_has_one_line_only_while_on() {
    let mut host = Host::enabled();
    host.context["overview"] = true.into();
    let view = host.view();
    assert_eq!(enabled_tabs(&view), ["overview"]);
    shows(&view, "overview", &["MAKO", "2×"]);
    host.act("advanced.adaptive", "true").unwrap();
    shows(&host.view(), "overview", &["Saída adaptativa"]);
    host.act("game.enabled", "false").unwrap();
    assert!(host.view().categories.is_empty());
}
