use super::*;

#[test]
fn installed_mods_are_reordered_by_dropping_and_by_keyboard() {
    let root = fixture_root("reorder");
    let comp = root.join("components/addons/nexus");
    fs::create_dir_all(&comp).unwrap();
    let game_dir = root.join("FakeValheim");
    fs::create_dir_all(game_dir.join("valheim_Data")).unwrap();
    fs::write(game_dir.join("valheim.x86_64"), b"\x7fELFfixture").unwrap();
    fs::write(game_dir.join("valheim_Data/globalgamemanagers"), b"fixture").unwrap();
    let mut svc = Service::new().unwrap();
    let host = json!({ "component_directory": comp });
    let ctx = json!({
        "language": "pt-BR", "directory": game_dir, "native_game": true, "game_name": "Valheim"
    });
    call_view(&mut svc, &host, &ctx);
    for name in ["Alfa", "Beta", "Gama"] {
        let path = root.join(format!("{name}.zip"));
        let mut zip = zip::ZipWriter::new(fs::File::create(&path).unwrap());
        zip.start_file(format!("plugins/{name}.dll"), zip::write::FileOptions::default()).unwrap();
        zip.write_all(name.as_bytes()).unwrap();
        zip.finish().unwrap();
        add_to_list(&mut svc, &host, &ctx, path.to_str().unwrap());
    }
    let names = |view: &View| installed_rows(view).into_iter().map(|row| row.1).collect::<Vec<_>>();
    let view = call_view(&mut svc, &host, &ctx);
    let start = names(&view);
    assert_eq!(start.len(), 3);
    let id = |view: &View, index: usize| installed_rows(view)[index].2.clone().expect("sortable row").value;

    let (first, last) = (id(&view, 0), id(&view, 2));
    let status = finish_job(&mut svc, &host, &ctx, "mods.reorder", &format!("{first}:{last}:after"));
    assert!(status["error"].is_null(), "{status}");
    let view = call_view(&mut svc, &host, &ctx);
    assert_eq!(names(&view), [&start[1], &start[2], &start[0]].map(String::clone));

    finish_job(&mut svc, &host, &ctx, "mods.reorder", &format!("{first}:up"));
    // A filtered list keeps the positions of the complete one.
    call_action(&mut svc, &host, &ctx, "mods.filter", Some(&start[0]));
    let view = call_view(&mut svc, &host, &ctx);
    assert_eq!(installed_rows(&view).iter().map(|row| row.0.as_str()).collect::<Vec<_>>(), ["2"]);
    call_action(&mut svc, &host, &ctx, "mods.filter", Some(""));

    // Closing the search only clears the search.
    call_action(&mut svc, &host, &ctx, "mods.search.toggle", None);
    call_view(&mut svc, &host, &ctx);
    svc.state.plugins.query = "sky".into();
    call_action(&mut svc, &host, &ctx, "mods.search.toggle", None);
    assert!(!svc.state.mod_search_open && svc.state.plugins.query == "sky");

    // A new profile copies the current one; the active profile offers no removal.
    call_action(&mut svc, &host, &ctx, "profiles.create_submit", Some("  Segundo  "));
    let view = call_view(&mut svc, &host, &ctx);
    let profiles = serde_json::to_string(view.categories.iter().find(|c| c.id == "profiles").unwrap()).unwrap();
    assert!(profiles.contains("\"Segundo\"") && !profiles.contains("profiles.delete"), "{profiles}");

    call_action(&mut svc, &host, &ctx, "mods.batch.toggle", None);
    let view = call_view(&mut svc, &host, &ctx);
    assert_eq!(names(&view), [&start[1], &start[0], &start[2]].map(String::clone));
    assert!(installed_rows(&view).iter().all(|row| row.2.is_none()), "selecting blocks ordering");

    paths::reset_for_test();
    let _ = fs::remove_dir_all(root);
}

#[test]
fn subpages_and_local_mod_lifecycle_validate() {
    let root = fixture_root("subpages");
    let comp = root.join("components/addons/nexus");
    fs::create_dir_all(&comp).unwrap();
    let game_dir = root.join("FakeValheim");
    fs::create_dir_all(game_dir.join("valheim_Data")).unwrap();
    fs::write(game_dir.join("valheim.x86_64"), b"\x7fELFfixture").unwrap();
    fs::write(game_dir.join("valheim_Data/globalgamemanagers"), b"fixture").unwrap();

    // Create a minimal .zip archive to import as a local mod
    let zip_path = root.join("TestPlugin.zip");
    {
        let file = fs::File::create(&zip_path).unwrap();
        let mut zw = zip::ZipWriter::new(file);
        let opts = zip::write::FileOptions::default();
        zw.start_file("plugins/TestPlugin.dll", opts).unwrap();
        zw.write_all(b"MZfake-plugin").unwrap();
        zw.finish().unwrap();
    }

    let mut svc = Service::new().unwrap();
    let host = json!({ "component_directory": comp });
    let ctx = json!({
        "language": "pt-BR",
        "directory": game_dir,
        "native_game": true,
        "game_name": "Valheim"
    });

    // Open full-screen Catalog subpage disconnected and verify explanatory gate + browser CTA
    let prev_tmp = crate::account_oauth::is_temporary().unwrap_or(false);
    let _ = api::set_temporary_storage(true);
    call_action(&mut svc, &host, &ctx, "mods.tile.catalog.empty", None);
    let cat_view = call_view(&mut svc, &host, &ctx);
    let sp = cat_view.subpage.as_ref().expect("catalog subpage open");
    assert!(sp.fullscreen);
    assert!(sp.title.is_empty() && sp.subtitle.is_empty());
    assert_eq!(sp.breadcrumbs.last().unwrap().label, "Catálogo Nexus");
    match sp.sections[0].controls.first() {
        Some(ui::Control::Callout {
            title,
            items,
            actions,
            ..
        }) => {
            assert_eq!(title, "Conecte sua conta do Nexus Mods");
            assert!(
                items.is_empty(),
                "disconnected callout should not render inner info items: {items:?}"
            );
            assert!(actions.iter().any(|c| matches!(
                c,
                ui::Control::Button { id, label, enabled: true, .. }
                    if id == "conn.login.primary" && label == "Conectar conta"
            )));
            assert!(actions.iter().any(|c| matches!(
                c,
                ui::Control::Link { url, .. } if url == "https://users.nexusmods.com/register"
            )));
        }
        other => panic!("expected disconnected Callout on catalog subpage, got {other:?}"),
    }
    call_action(&mut svc, &host, &ctx, "catalog.close", None);
    assert!(call_view(&mut svc, &host, &ctx).subpage.is_none());
    let _ = api::set_temporary_storage(prev_tmp);

    // Open Collection, Logs (with tab switching), and Profiles modal subpages
    call_action(&mut svc, &host, &ctx, "collection.open", None);
    let col_view = call_view(&mut svc, &host, &ctx);
    assert!(!col_view.subpage.as_ref().unwrap().fullscreen);
    let page = serde_json::to_string(col_view.subpage.as_ref().unwrap()).unwrap();
    assert!(page.contains("conn.login.primary"), "without an account the page asks for one: {page}");
    assert!(!page.contains("mods.tile.catalog") && !page.contains("catalog.open_associate"));
    call_action(&mut svc, &host, &ctx, "dialog.close", None);

    call_action(&mut svc, &host, &ctx, "logs.open", None);
    call_action(&mut svc, &host, &ctx, "logs.tab", Some("previous"));
    call_action(&mut svc, &host, &ctx, "logs.tab", Some("mods"));
    let log_view = call_view(&mut svc, &host, &ctx);
    assert!(!log_view.subpage.as_ref().unwrap().fullscreen);
    call_action(&mut svc, &host, &ctx, "dialog.close", None);

    call_action(&mut svc, &host, &ctx, "profiles.open", None);
    let prof_view = call_view(&mut svc, &host, &ctx);
    assert!(!prof_view.subpage.as_ref().unwrap().fullscreen);
    call_action(&mut svc, &host, &ctx, "dialog.close", None);

    // Import local mod, inspect it, and exercise batch selection mode
    let gid = add_to_list(&mut svc, &host, &ctx, zip_path.to_str().unwrap());
    let g = svc
        .rt
        .block_on(api::get_game(&gid))
        .unwrap()
        .expect("game created");
    let first_mod = g.mods.first().expect("mod imported");
    let msid = safe_id(&first_mod.id);
    call_action(&mut svc, &host, &ctx, &format!("mods.info.{msid}"), None);
    let insp = call_view(&mut svc, &host, &ctx);
    assert!(insp.subpage.is_some());
    call_action(&mut svc, &host, &ctx, "dialog.close", None);

    call_action(&mut svc, &host, &ctx, "mods.batch.toggle", None);
    call_action(&mut svc, &host, &ctx, "mods.batch.all", None);
    call_action(&mut svc, &host, &ctx, "mods.batch.toggle", None);
    let mods_with_items = call_view(&mut svc, &host, &ctx);
    let tiles = mods_with_items.categories[0].sections[0]
        .controls
        .iter()
        .find_map(|control| match control {
            ui::Control::Split { right, .. } => match right.first() {
                Some(ui::Control::TileGrid { stack: true, tiles }) => Some(tiles),
                _ => None,
            },
            _ => None,
        })
        .expect("the places a mod comes from");
    assert_eq!(
        tiles.iter().map(|tile| tile.id.as_str()).collect::<Vec<_>>(),
        ["mods.tile.catalog", "mods.import", "collection.open"]
    );
    assert!(shown(&mods_with_items, "mods").contains("mods.launch.primary"));

    paths::reset_for_test();
    let _ = fs::remove_dir_all(root);
}

fn game(mods: Value, running: bool) -> api::GameView {
    serde_json::from_value(json!({
        "id": "valheim", "name": "Valheim", "directory": "/fixture/game", "platform": "native",
        "compat_data": "", "proton": "", "nexus_domain": "valheim", "adapter": "deployment",
        "running": running, "deploy_method": "copy", "load_order_kind": "", "saves_supported": false,
        "game_tools": [], "mods": mods, "detected_mods": [], "frameworks": [],
    }))
    .unwrap()
}

fn installed_mod() -> Value {
    json!([{
        "id": "a", "name": "Alfa", "version": "1.0", "incomplete_label": false, "archive": "/fixture/a.zip",
        "size": 1048576, "installed": true, "enabled": true, "replace_originals": false, "has_fomod": false,
        "requirements": { "items": [], "complete": true },
    }])
}

#[test]
fn what_keeps_the_mods_from_working_is_shown_over_the_list_one_at_a_time() {
    let t = UiText::from_lang("pt-BR");
    let warning = |checks: Value, mods: Value| {
        dialogs::game_checks::warning(&t, &game(mods, false), Some(&checks))
            .map(|card| serde_json::to_string(&card).unwrap())
    };
    let checks = json!({ "checks": [
        { "kind": "unwanted_file", "path": "Data/old.esp" },
        { "kind": "large_address", "path": "Game.exe", "url": "https://example.org/patch" },
        { "kind": "missing_loader", "path": "BepInEx", "detail": "BepInEx 5.4 x64" },
    ], "extender_errors": [] });
    let card = warning(checks.clone(), installed_mod()).unwrap();
    assert!(card.contains("Falta o BepInEx") && card.contains("checks.dl_default"), "{card}");
    assert!(card.contains("Ver tudo (3)") && !card.contains("4 GB"), "{card}");
    assert!(warning(checks, json!([])).is_none(), "nothing to warn about before the first mod");

    let conflict = json!({ "checks": [{ "kind": "unwanted_file", "path": "Data/old.esp" }] });
    assert!(warning(conflict, installed_mod()).is_none(), "a possible conflict stays in the list");
    let errors = json!({ "checks": [], "extender_errors": [{ "dll": "a.dll" }] });
    assert!(warning(errors, installed_mod()).unwrap().contains("checks.show_all"));
}

#[test]
fn a_running_game_says_why_its_mods_are_locked() {
    let t = UiText::from_lang("pt-BR");
    let page = |running| {
        let game = game(installed_mod(), running);
        serde_json::to_string(&mods_tab::category(&t, &UiState::default(), &game, None)).unwrap()
    };
    let (open, closed) = (page(true), page(false));
    assert!(open.contains("Feche o jogo para mudar os mods.") && open.contains("mods.stop_game"));
    assert!(!closed.contains("Feche o jogo") && !closed.contains("mods.stop_game"));
    assert!(closed.contains("\"id\":\"mods.launch.primary\""));
}
