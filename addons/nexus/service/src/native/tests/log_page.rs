use super::*;

#[test]
fn an_open_log_follows_the_file_and_keeps_its_end() {
    let root = fixture_root("logs");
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
    assert_eq!(call_view(&mut svc, &host, &ctx).refresh_ms, None);
    let game_id = svc.state.active_game_id.clone().unwrap();
    let folder = svc.rt.block_on(api::logs_folder(&game_id)).unwrap();
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap();
    fs::write(folder.join("session-started-ms.txt"), (now.as_millis() - 1000).to_string()).unwrap();
    let write = |lines: usize| {
        // Long lines: far beyond the general limit for one text of the interface.
        let text = (1..=lines).map(|n| format!("{n} {}\n", "x".repeat(120))).collect::<String>();
        fs::write(folder.join("current.log"), text).unwrap();
    };
    let shown = |view: &View| {
        let page = view.subpage.as_ref().expect("log page");
        page.sections[0]
            .controls
            .iter()
            .find_map(|control| match control {
                ui::Control::LogViewer { text, more_id, actions, .. } => {
                    Some((text.clone(), more_id.is_some(), actions.len()))
                }
                _ => None,
            })
            .unwrap()
    };
    let last = |text: &str| text.lines().last().unwrap().split(' ').next().unwrap().to_owned();

    write(1200);
    call_action(&mut svc, &host, &ctx, "logs.open", None);
    let view = call_view(&mut svc, &host, &ctx);
    assert_eq!(view.refresh_ms, Some(2500));
    let (text, more, latest) = shown(&view);
    assert_eq!((text.lines().count(), last(&text).as_str(), more, latest), (1000, "1200", true, 0));

    // A plain refresh, without any action, brings the new lines.
    write(1300);
    assert!(svc.state.cached_log_view.is_some());
    let view = call_view(&mut svc, &host, &ctx);
    assert_eq!(last(&shown(&view).0), "1300");
    assert_eq!(ids(&view), ["mods", "downloads", "profiles", "diagnostics", "usage", "management"]);

    call_action(&mut svc, &host, &ctx, "logs.more", None);
    let (text, more, latest) = shown(&call_view(&mut svc, &host, &ctx));
    assert_eq!((text.lines().count(), more, latest), (1300, false, 1));
    call_action(&mut svc, &host, &ctx, "logs.latest", None);
    assert_eq!(shown(&call_view(&mut svc, &host, &ctx)).0.lines().count(), 1000);

    // The settings page never receives the log of a game.
    let settings = json!({ "language": "pt-BR", "directory": null, "native_game": false });
    assert!(call_view(&mut svc, &host, &settings).subpage.is_none());

    call_action(&mut svc, &host, &ctx, "logs.tab", Some("mods"));
    assert_eq!(call_view(&mut svc, &host, &ctx).refresh_ms, Some(6000));
    // A collection link opens even while a log is on screen.
    use tauri_shim::Emitter;
    tauri_shim::app_handle().emit("nexus-collection-request", "collections/linked").unwrap();
    call_view(&mut svc, &host, &ctx);
    assert!(matches!(svc.state.subpage, Some(Subpage::Collection)));
    assert_eq!(svc.state.collection.reference, "collections/linked");
    call_action(&mut svc, &host, &ctx, "dialog.close", None);
    assert_eq!(call_view(&mut svc, &host, &ctx).refresh_ms, None);

    paths::reset_for_test();
    let _ = fs::remove_dir_all(root);
}
