use super::*;

#[test]
fn hub_has_three_pages_and_a_game_only_shows_what_is_its_own() {
    let fixture = Fixture::valheim("views");
    let mut svc = Service::new().unwrap();

    let hub = call_view(&mut svc, &fixture.host, &fixture.hub);
    assert!(hub.subpage.is_none());
    assert_eq!(ids(&hub), ["account", "backups", "advanced"]);
    assert!(shown(&hub, "account").contains("conn.login.primary"));
    let backups = shown(&hub, "backups");
    for action in ["backup.per_game", "backup.export_zip", "backup.restore_zip", "backup.delete_all"] {
        assert!(backups.contains(action), "{action}");
    }
    let advanced = shown(&hub, "advanced");
    for action in ["conn.storage.temporary", "hub.restore-backup-preference", "folder-button"] {
        assert!(advanced.contains(action), "{action}");
    }

    let game = call_view(&mut svc, &fixture.host, &fixture.game);
    assert_eq!(
        ids(&game),
        ["mods", "downloads", "profiles", "diagnostics", "usage", "management"]
    );
    let mods_cat = &game.categories[0];
    assert!(matches!(
        mods_cat.sections[0].controls.first(),
        Some(ui::Control::EmptyState { title, subtitle, actions })
            if title == "Nenhum mod instalado"
                && subtitle.contains("não é preciso conta")
                && actions.iter().map(|tile| tile.id.as_str()).collect::<Vec<_>>()
                    == ["mods.tile.catalog.empty", "mods.import", "collection.open"]
    ));

    // The reset shortcut of the launcher lands here: everything is visible at once.
    let management = shown(&game, "management");
    for own in ["conn.login.primary", "backup.game.", "backup.game_del.", "backup.recover_dir", "mgmt.reset_game", "Pasta do jogo"] {
        assert!(management.contains(own), "{own}");
    }
    assert!(!management.contains("pill-tabs"));
    let page = serde_json::to_string(&game).unwrap();
    for general in ["backup.per_game", "backup.export_zip", "backup.restore_zip", "backup.delete_all"] {
        assert!(!page.contains(general), "{general} applies to every game");
    }
}

#[test]
fn only_another_game_discards_the_choices_of_the_page() {
    let mut svc = Service::new().unwrap();
    svc.sync_active_game("first");
    svc.state.plugins.query = "sky".into();
    svc.state.collection.optional.insert(7);
    svc.state.mod_filter = "ui".into();
    svc.sync_active_game("first");
    assert_eq!(svc.state.plugins.query, "sky");

    svc.state.collection.reference = "collections/first".into();
    svc.sync_active_game("second");
    assert!(svc.state.plugins.query.is_empty() && svc.state.mod_filter.is_empty());
    assert!(svc.state.collection.optional.is_empty() && svc.state.collection.reference.is_empty());
}

#[test]
fn unsupported_game_only_says_so_and_writes_nothing() {
    crate::commands::nexus_downloads::clear_for_test();
    paths::reset_for_test();
    let root = fixture_root("unsupported");
    let comp = root.join("components/addons/nexus");
    fs::create_dir_all(&comp).unwrap();
    let game_dir = root.join("UnsupportedGame");
    fs::create_dir_all(&game_dir).unwrap();
    fs::write(game_dir.join("unknown_game.x86_64"), b"\x7fELFfixture").unwrap();

    let mut svc = Service::new().unwrap();
    let host = json!({ "component_directory": comp });
    let ctx = json!({
        "language": "pt-BR",
        "directory": game_dir,
        "native_game": true,
        "game_name": "Unsupported Sandbox"
    });

    let view = call_view(&mut svc, &host, &ctx);
    assert_eq!(ids(&view), ["mods", "management"]);
    assert!(shown(&view, "mods").contains("Unsupported Sandbox ainda não tem suporte a mods"));
    assert!(shown(&view, "management").contains("conn.login.primary"));
    let managed = json!({ "language": "pt-BR", "directory": game_dir, "native_game": false, "game_name": "Clair Obscur: Expedition 33" });
    let incomplete = shown(&call_view(&mut svc, &host, &managed), "mods");
    assert!(incomplete.contains("O jogo não está completo nesta pasta") && incomplete.contains("Shipping.exe"));
    assert!(!incomplete.contains("ainda não tem suporte"));
    assert!(!serde_json::to_string(&view).unwrap().contains("\"enabled\":false"), "no dead ends");
    assert!(!comp.join("library.json").exists() || {
        let saved = fs::read_to_string(comp.join("library.json")).unwrap();
        !saved.contains("Unsupported Sandbox") && !saved.contains("UnsupportedGame")
    });

    crate::commands::nexus_downloads::clear_for_test();
    paths::reset_for_test();
    let _ = fs::remove_dir_all(root);
}

#[test]
fn a_game_without_a_folder_says_what_is_missing() {
    let fixture = Fixture::valheim("no-folder");
    let mut svc = Service::new().unwrap();
    let context = json!({ "language": "pt-BR", "directory": null, "native_game": true, "game_id": "local:unknown" });
    let view = call_view(&mut svc, &fixture.host, &context);
    assert_eq!(ids(&view), ["mods", "management"]);
    assert!(shown(&view, "mods").contains("Falta a pasta do jogo"));
    assert!(view.notice.is_none());
}

#[test]
fn one_shot_select_category_downloads_closes_catalog_subpage() {
    crate::commands::nexus_downloads::clear_for_test();
    paths::reset_for_test();
    let root = fixture_root("redirect");
    let comp = root.join("components/addons/nexus");
    fs::create_dir_all(&comp).unwrap();
    let game_dir = root.join("FakeValheim");
    fs::create_dir_all(game_dir.join("valheim_Data")).unwrap();
    fs::write(game_dir.join("valheim.x86_64"), b"\x7fELFfixture").unwrap();
    fs::write(game_dir.join("valheim_Data/globalgamemanagers"), b"fixture").unwrap();

    let mut svc = Service::new().unwrap();
    let host = json!({ "component_directory": comp });
    let ctx = json!({
        "language": "pt-BR",
        "directory": game_dir,
        "native_game": true,
        "game_name": "Valheim"
    });

    let _ = call_view(&mut svc, &host, &ctx);
    let gid = svc.state.active_game_id.clone().unwrap();

    // 1. tauri_shim redirect from external NXM closes Catalog subpage and emits select_category once
    svc.state.subpage = Some(Subpage::Catalog);
    tauri_shim::request_category_redirect(Some(&gid), "downloads");
    let v1 = call_view(&mut svc, &host, &ctx);
    assert_eq!(v1.select_category.as_deref(), Some("downloads"));
    assert!(v1.subpage.is_none());

    let v2 = call_view(&mut svc, &host, &ctx);
    assert!(v2.select_category.is_none());

    // 2. pending_select_category closes Collection subpage and emits select_category once
    svc.state.subpage = Some(Subpage::Collection);
    svc.state.pending_select_category = Some("downloads".into());
    let v3 = call_view(&mut svc, &host, &ctx);
    assert_eq!(v3.select_category.as_deref(), Some("downloads"));
    assert!(v3.subpage.is_none());

    let v4 = call_view(&mut svc, &host, &ctx);
    assert!(v4.select_category.is_none());

    crate::commands::nexus_downloads::clear_for_test();
    paths::reset_for_test();
    let _ = fs::remove_dir_all(root);
}
