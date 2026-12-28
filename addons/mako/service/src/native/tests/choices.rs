//! What each control saves, and what may be saved in each state.
use super::{hides, shows, Host};
use peligames_mako::Settings;
use serde_json::{json, Value};
use std::{fs, path::Path};

#[test]
fn every_control_reaches_the_saved_settings() {
    let mut host = Host::enabled();
    for (id, value) in [
        ("game.multiplier", "4"),
        ("game.mode", "quality"),
        ("advanced.adaptive", "true"),
        ("advanced.target", "144"),
        ("advanced.generate", "false"),
        ("advanced.cap", "5000"),
        ("advanced.threshold", "120.4"),
        ("advanced.flow", "0.5"),
        ("advanced.performance", "true"),
        ("advanced.ultra", "true"),
        ("advanced.fp16", "false"),
        ("advanced.gpu", "0000:03:00.0"),
        ("advanced.scaling", "true"),
        ("advanced.method", "mako"),
        ("advanced.factor", "1.75"),
        ("advanced.sharpness", "0.25"),
    ] {
        host.act(id, value).unwrap_or_else(|e| panic!("{id}: {e}"));
        host.view();
    }
    let saved = host.saved();
    assert_eq!(
        (saved.multiplier, saved.mako_fg_mode.as_str()),
        (4, "quality")
    );
    assert_eq!((saved.adaptive, saved.target_fps), (true, 144));
    assert_eq!((saved.base_fps_cap, saved.refresh_threshold), (1000, 120));
    assert_eq!((saved.flow_scale, saved.performance), (0.5, true));
    assert_eq!((saved.ultra_performance, saved.allow_fp16), (true, false));
    assert_eq!(
        (saved.live_enabled, saved.gpu.as_str()),
        (false, "0000:03:00.0")
    );
    assert_eq!(
        (saved.scaling_enabled, saved.scaling_method.as_str()),
        (true, "mako")
    );
    assert_eq!(
        (saved.scaling_factor, saved.scaling_sharpness),
        (1.75, 0.25)
    );
    let view = host.view();
    shows(
        &view,
        "game",
        &["Geração pausada", "game.resume", "Máximo de quadros"],
    );
    shows(
        &view,
        "advanced",
        &["advanced.target", "advanced.factor", "advanced.gpu"],
    );
    host.act("advanced.cap", "").unwrap();
    host.act("advanced.target", "").unwrap();
    assert_eq!(
        (host.saved().base_fps_cap, host.saved().target_fps),
        (0, 60)
    );
    assert!(host.act("game.multiplier", "9").is_err());
    assert!(host.act("advanced.factor", "NaN").is_err());
    assert_eq!(host.saved().multiplier, 4);
}

#[test]
fn a_model_without_the_dll_waits_and_does_not_hold_other_choices() {
    let mut host = Host::enabled();
    let before = host.selection().clone();
    host.act("advanced.model", "lossless-scaling").unwrap();
    assert_eq!(host.selection(), &before);
    shows(
        &host.view(),
        "advanced",
        &["Falta a Lossless.dll", "advanced.dll"],
    );
    host.act("game.multiplier", "3").unwrap();
    assert_eq!(host.saved().multiplier, 3);
    assert_eq!(host.saved().frame_generation_model, "mako-fg");
    let error = host
        .act("advanced.dll", "/missing/Lossless.dll")
        .unwrap_err();
    assert!(error.contains("Escolha a Lossless.dll"));
    let dll = host.files.dll();
    host.act("advanced.dll", dll.to_str().unwrap()).unwrap();
    let saved = host.saved();
    assert_eq!(saved.frame_generation_model, "lossless-scaling");
    assert_eq!(
        (saved.multiplier, Path::new(&saved.dll)),
        (3, dll.as_path())
    );
    let view = host.view();
    hides(&view, "advanced", &["Falta a Lossless.dll"]);
    hides(&view, "game", &["game.mode"]);
    // The file went away: the card asks for it where the game is turned on.
    fs::remove_file(dll).unwrap();
    shows(&host.view(), "game", &["Falta a Lossless.dll", "game.dll"]);
    host.act("game.enabled", "false").unwrap();
}

#[test]
fn the_dll_of_a_steam_library_is_found_without_asking() {
    let mut host = Host::enabled();
    let library = host.files.0.join("library");
    let folder = library.join("steamapps/common/Lossless Scaling");
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("Lossless.dll"), b"MZfixture").unwrap();
    host.context["launch"]["steam_libraries"] = json!([library]);
    host.act("advanced.model", "lossless-scaling").unwrap();
    assert_eq!(Path::new(&host.saved().dll), folder.join("Lossless.dll"));
}

#[test]
fn an_open_game_changes_only_what_reloads() {
    let mut host = Host::enabled();
    let selection = host.selection().clone();
    host.context["running"] = true.into();
    let view = host.view();
    shows(
        &view,
        "game",
        &["Jogo aberto · gerando 2×", "game.pause", "game.multiplier"],
    );
    hides(&view, "game", &["game.enabled", "game.mode"]);
    shows(&view, "advanced", &["advanced.flow", "advanced.cap"]);
    hides(
        &view,
        "advanced",
        &["advanced.model", "advanced.ultra", "advanced.fp16"],
    );
    host.act("game.multiplier", "5").unwrap();
    host.act("game.pause", "").unwrap();
    assert_eq!(host.selection(), &selection);
    let view = host.view();
    shows(&view, "game", &["geração pausada", "game.resume"]);
    let profile = selection["data"]["profile"].as_str().unwrap();
    let config = fs::read_to_string(Path::new(profile).with_extension("toml")).unwrap();
    assert!(config.contains("multiplier = 5"));
    for id in ["game.enabled", "advanced.model", "reset.open"] {
        assert!(host
            .act(id, "true")
            .unwrap_err()
            .contains("jogo está aberto"));
    }
    // What was changed while the game was open stays for the next launch.
    host.context["running"] = false.into();
    host.act("advanced.ultra", "true").unwrap();
    assert_eq!(host.saved().multiplier, 5);
}

#[test]
fn reset_asks_first_and_returns_to_the_defaults() {
    let mut host = Host::enabled();
    host.act("game.multiplier", "5").unwrap();
    hides(&host.view(), "reset", &["reset.confirm"]);
    host.act("reset.open", "").unwrap();
    shows(
        &host.view(),
        "reset",
        &["reset.confirm", "Redefinir o MAKO neste jogo?"],
    );
    host.act("reset.cancel", "").unwrap();
    hides(&host.view(), "reset", &["reset.confirm"]);
    assert_eq!(host.saved().multiplier, 5);
    host.act("reset.open", "").unwrap();
    host.act("reset.confirm", "").unwrap();
    assert_eq!(host.selection()["enabled"], false);
    assert_eq!(host.saved().multiplier, Settings::default().multiplier);
    hides(&host.view(), "reset", &["reset.confirm"]);
}

#[test]
fn unknown_errors_and_controls_keep_their_detail() {
    let mut host = Host::enabled();
    let error = host.act("advanced.unknown", "").unwrap_err();
    assert!(
        error.starts_with("O MAKO não conseguiu concluir."),
        "{error}"
    );
    assert!(error.contains("advanced.unknown"));
}

#[test]
fn being_turned_off_by_the_host_frees_the_runtime_and_keeps_the_settings() {
    let mut host = Host::enabled();
    host.act("game.multiplier", "4").unwrap();
    host.act("game.mode", "quality").unwrap();
    host.act("advanced.model", "lossless-scaling").unwrap();
    // Another frame generator was turned on: the host changes only its own record.
    host.context["launch"]["selection"]["enabled"] = false.into();
    host.context["launch"]["selection"]["data"]["enabled"] = false.into();
    // While the game is open its profile is left alone.
    host.context["running"] = true.into();
    hides(&host.view(), "management", &["\"runtime.remove\""]);
    host.context["running"] = false.into();
    let view = host.view();
    shows(&view, "management", &["\"runtime.remove\""]);
    hides(&view, "management", &["desligue-o antes"]);
    host.act("game.enabled", "true").unwrap();
    let saved = host.saved();
    assert_eq!((saved.multiplier, saved.enabled), (4, true));
    assert_eq!(saved.mako_fg_mode, "quality");
    assert_eq!(saved.frame_generation_model, "mako-fg");
}

/// What the host sends for a game that still uses the script of an older version.
fn legacy() -> Host {
    let mut host = Host::downloaded();
    let script = host.files.profile();
    // Without the owner that is recorded today, and changed since it was named.
    fs::remove_file(script.with_extension("game")).unwrap();
    let path = script.with_extension("json");
    let mut settings: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    settings["multiplier"] = 3.into();
    fs::write(path, settings.to_string()).unwrap();
    let data = json!({"enabled": true, "legacy_profile": script, "overlay_enabled": false});
    host.context["launch"]["selection"] = json!({"enabled": true, "data": data});
    host
}

#[test]
fn an_old_script_keeps_its_settings_and_the_first_choice_replaces_it() {
    let mut host = legacy();
    let view = host.view();
    shows(&view, "game", &["game.mode", "\"value\":\"3\""]);
    host.act("game.mode", "quality").unwrap();
    let data = &host.selection()["data"];
    assert!(data["legacy_profile"].is_null() && data["profile"].is_string());
    let saved = host.saved();
    assert_eq!((saved.multiplier, saved.enabled), (3, true));
    host.act("game.enabled", "false").unwrap();
    shows(&host.view(), "management", &["\"runtime.remove\""]);
}

#[test]
fn resetting_the_game_in_the_launcher_also_frees_an_old_script() {
    let mut host = legacy();
    hides(&host.view(), "management", &["\"runtime.remove\""]);
    host.context["launch"]["selection"]["enabled"] = false.into();
    host.context["launch"]["selection"]["data"]["enabled"] = false.into();
    shows(&host.view(), "management", &["\"runtime.remove\""]);
    host.act("game.enabled", "true").unwrap();
    assert_eq!(host.saved().multiplier, 3);
}

#[test]
fn unreadable_settings_leave_the_reset_within_reach() {
    let mut host = Host::enabled();
    let selections = host.files.0.join("profiles/selections");
    for entry in fs::read_dir(selections).unwrap() {
        let path = entry.unwrap().path();
        if path
            .extension()
            .is_some_and(|extension| extension == "json")
        {
            fs::write(path, "{").unwrap();
        }
    }
    let profile = host.selection()["data"]["profile"].as_str().unwrap();
    fs::write(Path::new(profile).with_extension("json"), "{").unwrap();
    shows(&host.view(), "reset", &["reset.open"]);
    host.act("reset.open", "").unwrap();
    host.act("reset.confirm", "").unwrap();
    assert_eq!(host.selection()["enabled"], false);
    host.act("game.enabled", "true").unwrap();
    assert!(host.saved().enabled);
}

#[test]
fn a_replaced_component_folder_is_explained_in_the_language_of_the_request() {
    let host = Host::enabled();
    let link = host.files.0.join("link");
    std::os::unix::fs::symlink(host.files.0.join("mako"), &link).unwrap();
    let call = |language: &str| {
        let request = json!({"context": {"language": language}, "action": null});
        let host_facts = json!({"component_directory": link});
        let params = json!({"host": host_facts, "request": request});
        host.service.handle("native.view", params).unwrap_err()
    };
    assert!(call("pt-BR").message.contains("Devolva a pasta original"));
    assert!(call("en").message.contains("Put the original folder back"));
}
