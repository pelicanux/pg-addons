use super::*;

#[test]
fn per_game_downloads_claim_waiting_and_hide_history() {
    crate::commands::nexus_downloads::clear_for_test();
    paths::reset_for_test();
    let root = fixture_root("downloads-history");
    let comp = root.join("components/addons/nexus");
    fs::create_dir_all(&comp).unwrap();
    let game_dir = root.join("FakeValheim");
    fs::create_dir_all(game_dir.join("valheim_Data")).unwrap();
    fs::write(game_dir.join("valheim.x86_64"), b"\x7fELFfixture").unwrap();
    fs::write(game_dir.join("valheim_Data/globalgamemanagers"), b"fixture").unwrap();

    let mut svc = Service::new().unwrap();
    // Isolate legacy-library lookups from games registered by other tests.
    let previous_config = std::env::var_os("XDG_CONFIG_HOME");
    #[allow(unused_unsafe)]
    unsafe {
        std::env::set_var("XDG_CONFIG_HOME", root.join("xdg-config"));
    }
    compat::paths::set_component_directory(&comp);
    let host = json!({ "component_directory": comp });
    let ctx = json!({
        "language": "pt-BR",
        "directory": game_dir,
        "native_game": true,
        "game_name": "Valheim"
    });

    // Register Valheim first, then receive an nxm:// link: it must bind to this game.
    let _ = call_view(&mut svc, &host, &ctx);
    let gid = svc.state.active_game_id.clone().unwrap();
    let real_valheim = svc.rt.block_on(api::get_game(&gid)).unwrap().unwrap();
    api::receive_nxm("nxm://valheim/mods/42/files/77?key=k1&expires=9999999999").unwrap();
    for _ in 0..100 {
        if !api::list_downloads().unwrap().is_empty() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    let _ = call_view(&mut svc, &host, &ctx);
    let view = call_view(&mut svc, &host, &ctx);

    // Verify strict per-game download filtering against another game's entries
    let dl_a = crate::commands::nexus_downloads::Download {
        id: "dl-a".into(),
        domain: "valheim".into(),
        mod_id: 10,
        file_id: 1,
        game_id: Some(gid.clone()),
        name: "Valheim Mod A".into(),
        status: "downloading".into(),
        received: 0,
        speed: None,
        total: None,
        error: None,
        requirements: None,
        auto_install: false,
        mod_entry_id: None,
        collection: None,
    };
    let dl_b = crate::commands::nexus_downloads::Download {
        id: "dl-b".into(),
        domain: "skyrimspecialedition".into(),
        mod_id: 20,
        file_id: 2,
        game_id: Some("other-game".into()),
        name: "Skyrim Mod B".into(),
        status: "downloading".into(),
        received: 0,
        speed: None,
        total: None,
        error: None,
        requirements: None,
        auto_install: false,
        mod_entry_id: None,
        collection: None,
    };
    let dl_c = crate::commands::nexus_downloads::Download {
        id: "dl-c".into(),
        domain: "skyrimspecialedition".into(),
        mod_id: 30,
        file_id: 3,
        game_id: None,
        name: "Unclaimed Skyrim".into(),
        status: "waiting".into(),
        received: 0,
        speed: None,
        total: None,
        error: None,
        requirements: None,
        auto_install: false,
        mod_entry_id: None,
        collection: None,
    };
    let dl_d = crate::commands::nexus_downloads::Download {
        id: "dl-d".into(),
        domain: "valheim".into(),
        mod_id: 40,
        file_id: 4,
        game_id: None,
        name: "Unclaimed Valheim".into(),
        status: "waiting".into(),
        received: 0,
        speed: None,
        total: None,
        error: None,
        requirements: None,
        auto_install: false,
        mod_entry_id: None,
        collection: None,
    };
    let mut dropped = dl_a.clone();
    dropped.id = "dl-dropped".into();
    dropped.status = "cancelled".into();
    let mut failed = dl_a.clone();
    failed.status = "error".into();
    failed.error = Some("Sem conexão.".into());
    let all = vec![dl_a, dl_b, dl_c, dl_d, dropped];
    let filtered = downloads_tab::filter_game_downloads(&all, &real_valheim);
    let filtered_ids: Vec<&str> = filtered.iter().map(|d| d.id.as_str()).collect();
    assert_eq!(filtered_ids, vec!["dl-d", "dl-a"]);
    let page = |downloads: &[crate::commands::nexus_downloads::Download]| {
        serde_json::to_value(downloads_tab::category(&UiText::from_lang("pt-BR"), &real_valheim, downloads)).unwrap()
    };
    let running = page(&all);
    assert_eq!(running["label"], "Downloads (2)");
    assert_eq!(running["sections"][0]["controls"][0]["kind"], "status-card", "the queue comes first");
    assert!(running.to_string().contains("Cancelar") && !running.to_string().contains("Tirar da lista"));
    let failed = page(&[failed]).to_string();
    assert!(failed.contains("Tirar da lista") && !failed.contains("Cancelar"));
    assert_eq!(failed.contains("system.register_nxm"), !api::nxm_handler_registered());
    let mut claimed = api::list_downloads()
        .unwrap()
        .into_iter()
        .find(|d| d.mod_id == 42 && d.file_id == 77)
        .expect("download received");
    if claimed.game_id.is_none() {
        // Ambiguous domain (several Valheim copies): the user starts it for this game.
        api::start_download(&claimed.id, &gid).unwrap();
        claimed = api::list_downloads()
            .unwrap()
            .into_iter()
            .find(|d| d.id == claimed.id)
            .unwrap();
    }
    assert_eq!(claimed.game_id.as_deref(), Some(gid.as_str()));
    assert_ne!(claimed.status, "waiting");
    let dl_cat_json = shown(&view, "downloads");
    assert!(dl_cat_json.contains("Mod 42"));
    assert!(dl_cat_json.contains("status-card"));
    assert!(!dl_cat_json.contains("dl.receive_nxm"));
    assert!(!dl_cat_json.contains("dl.refresh"));

    // Cancel first download -> written to persistent per-game downloads-history.json
    call_action(
        &mut svc,
        &host,
        &ctx,
        &format!("dl.cancel.{}", safe_id(&claimed.id)),
        None,
    );
    // Receive and cancel a second download so we have two distinct history entries
    api::receive_nxm("nxm://valheim/mods/99/files/101?key=k2&expires=9999999999").unwrap();
    let second = api::list_downloads()
        .unwrap()
        .into_iter()
        .find(|d| d.mod_id == 99 && d.file_id == 101)
        .expect("second download");
    if second.game_id.is_none() {
        api::start_download(&second.id, &gid).unwrap();
    }
    call_action(
        &mut svc,
        &host,
        &ctx,
        &format!("dl.cancel.{}", safe_id(&second.id)),
        None,
    );

    let history = api::download_history(&gid);
    assert_eq!(history.len(), 2);

    // Clear live queue to simulate fresh session restart while disk history persists
    crate::commands::nexus_downloads::clear_for_test();
    let restarted = call_view(&mut svc, &host, &ctx);
    let hist_json = shown(&restarted, "downloads");
    assert!(!hist_json.contains("Histórico de downloads"));
    assert!(!hist_json.contains("Mod 42"));
    assert!(!hist_json.contains("Mod 99"));

    // What an earlier session left halfway comes back, and leaves the disk with its card.
    let folder = crate::commands::nexus_downloads::leave_partial_for_test(&gid, "valheim", 55, 66);
    let stopped = shown(&call_view(&mut svc, &host, &ctx), "downloads");
    assert!(stopped.contains("Parado · 1,0 MB / 4,0 MB") && stopped.contains("Continuar"), "{stopped}");
    assert!(stopped.contains("Isto apaga a parte que já foi baixada."));
    let mut left = api::list_downloads().unwrap();
    assert_eq!((left.len(), left[0].status.as_str(), left[0].received), (1, "paused", 1 << 20));
    let left = left.remove(0);
    // Asking for it again on the site goes on with the same card.
    // The runtime that the program keeps may belong to a test that is over: this one has its own.
    let runtime = svc.rt.handle().clone();
    let entered = runtime.enter();
    api::receive_nxm("nxm://valheim/mods/55/files/66?key=k3&expires=9999999999").unwrap();
    let again = api::list_downloads().unwrap();
    assert_eq!((again.len(), &again[0].id, again[0].received), (1, &left.id, 1 << 20));
    // Stopping it keeps what has arrived, also for the next session.
    api::cancel_download(&left.id).unwrap();
    let until = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while api::list_downloads().unwrap()[0].status == "pausing" && std::time::Instant::now() < until {
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert_eq!(api::list_downloads().unwrap()[0].status, "paused");
    drop(entered);
    crate::commands::nexus_downloads::clear_for_test();
    assert!(folder.is_dir());
    let _ = call_view(&mut svc, &host, &ctx);
    let last = api::list_downloads().unwrap();
    assert_eq!((last.len(), last[0].status.as_str()), (1, "paused"));
    api::cancel_download(&last[0].id).unwrap();
    assert!(!folder.exists());

    crate::commands::nexus_downloads::clear_for_test();
    #[allow(unused_unsafe)]
    unsafe {
        match &previous_config {
            Some(v) => std::env::set_var("XDG_CONFIG_HOME", v),
            None => std::env::remove_var("XDG_CONFIG_HOME"),
        }
    }
    paths::reset_for_test();
    let _ = fs::remove_dir_all(root);
}

#[test]
fn nxm_desktop_matches_binary_checks_exec_target_and_rejects_legacy_binary() {
    let addon_bin = std::path::PathBuf::from("/opt/peligames/addons/nexus/0.1.0/bin/nexus-service");
    let addon_bin_spaces =
        std::path::PathBuf::from("/opt/peli games/addons/nexus/nexus-service");

    let legacy_desktop = "[Desktop Entry]\nType=Application\nName=PeliGames\nExec=/usr/bin/env \"/home/user/.local/share/PeliGames/peligames\" %u\n";
    assert!(!api::nxm_desktop_matches_binary(legacy_desktop, &addon_bin));

    let missing_flag = format!(
        "[Desktop Entry]\nExec=/usr/bin/env {} %u\n",
        crate::core::pelinstall::exec_arg(&addon_bin.to_string_lossy()).unwrap()
    );
    assert!(!api::nxm_desktop_matches_binary(&missing_flag, &addon_bin));

    let valid_desktop = format!(
        "[Desktop Entry]\nExec=/usr/bin/env {} --nxm %u\n",
        crate::core::pelinstall::exec_arg(&addon_bin.to_string_lossy()).unwrap()
    );
    assert!(api::nxm_desktop_matches_binary(&valid_desktop, &addon_bin));

    let valid_spaces = format!(
        "[Desktop Entry]\nExec=/usr/bin/env {} --nxm %u\n",
        crate::core::pelinstall::exec_arg(&addon_bin_spaces.to_string_lossy()).unwrap()
    );
    assert!(api::nxm_desktop_matches_binary(&valid_spaces, &addon_bin_spaces));
}

#[test]
fn a_finished_download_installs_from_the_queue() {
    let fixture = Fixture::valheim("queue-install");
    let mut svc = Service::new().unwrap();
    let archive = fixture.archive("Alfa", "plugins/Alfa.dll");
    let game_id = add_to_list(&mut svc, &fixture.host, &fixture.game, &archive);
    let game = svc.rt.block_on(api::get_game(&game_id)).unwrap().unwrap();
    let id = format!("dl.install.any.{}", safe_id(&game.mods[0].id));
    let status = finish_job(&mut svc, &fixture.host, &fixture.game, &id, "");
    assert!(status["error"].is_null(), "{status}");
    assert!(svc.rt.block_on(api::get_game(&game_id)).unwrap().unwrap().mods[0].installed);
}
