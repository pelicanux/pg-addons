//! The pages while a large mod occupies the library.
use super::*;
use crate::commands::{api, nexus_busy};
use std::time::Instant;

/// Runs `check` while long work is going on.
fn while_busy(svc: &mut Service, check: impl FnOnce(&mut Service)) {
    let (running, started) = std::sync::mpsc::channel();
    let (finish, finished) = tokio::sync::oneshot::channel::<()>();
    let work = svc.rt.spawn(nexus_busy::long(async move {
        running.send(()).unwrap();
        let _ = finished.await;
    }));
    started.recv().unwrap();
    check(svc);
    finish.send(()).unwrap();
    svc.rt.block_on(work).unwrap();
}

#[test]
fn the_page_answers_while_a_large_mod_occupies_the_library() {
    let fixture = Fixture::valheim("busy");
    let mut svc = Service::new().unwrap();
    let archive = fixture.archive("Alfa", "plugins/Alfa.dll");
    add_to_list(&mut svc, &fixture.host, &fixture.game, &archive);
    let before = call_view(&mut svc, &fixture.host, &fixture.game);
    while_busy(&mut svc, |svc| {
        let asked = Instant::now();
        let view = call_view(svc, &fixture.host, &fixture.game);
        assert!(asked.elapsed() < Duration::from_secs(5));
        assert_eq!(view.refresh_ms, Some(900));
        assert_eq!(installed_rows(&view).len(), installed_rows(&before).len());
        let hub = call_view(svc, &fixture.host, &fixture.hub);
        assert_eq!(hub.categories.len(), 1, "a page not seen yet waits for its turn");
        let refused = svc.handle("native.action", json!({ "host": fixture.host, "request": {
            "context": fixture.game, "action": { "id": "mods.batch.toggle", "value": null } } }));
        assert!(refused.unwrap_err().message.contains("Espere terminar"));
    });
    call_action(&mut svc, &fixture.host, &fixture.game, "mods.batch.toggle", None);
}

#[test]
fn long_work_waits_for_the_request_being_answered() {
    let svc = Service::new().unwrap();
    let turn = nexus_busy::turn(Duration::ZERO).expect("nothing is running");
    let work = svc.rt.spawn(nexus_busy::long(async {}));
    std::thread::sleep(Duration::from_millis(50));
    assert!(!work.is_finished());
    drop(turn);
    svc.rt.block_on(work).unwrap();
}

#[test]
fn a_file_of_the_person_is_copied_and_a_download_is_moved() {
    let fixture = Fixture::valheim("moved");
    let mut svc = Service::new().unwrap();
    let archive = fixture.archive("Alfa", "plugins/Alfa.dll");
    let game_id = add_to_list(&mut svc, &fixture.host, &fixture.game, &archive);
    assert!(std::path::Path::new(&archive).is_file());

    let game = svc.rt.block_on(api::get_game(&game_id)).unwrap().unwrap();
    let library = std::path::PathBuf::from(game.mods_dir.unwrap());
    let downloads = library.parent().unwrap().join("downloads/partial/one");
    fs::create_dir_all(&downloads).unwrap();
    let received = downloads.join("Beta-1-1-0-1.zip");
    fs::copy(&archive, &received).unwrap();
    svc.rt.block_on(api::import_archive(&game_id, received.to_str().unwrap())).unwrap();
    assert!(!received.exists());
    let game = svc.rt.block_on(api::get_game(&game_id)).unwrap().unwrap();
    assert_eq!(game.mods.len(), 2);
    assert_eq!(fs::read_dir(&library).unwrap().count(), 2);
}

/// Set `TMPDIR` to a folder on the disk of the archive: the archive enters by a hard link.
#[test]
#[ignore = "Installs a real Skyrim SE mod of PELIGAMES_TEST_MOD_ARCHIVE in a fixture"]
fn no_request_nears_the_limit_of_the_host_with_a_real_large_mod() {
    let archive = std::path::PathBuf::from(std::env::var("PELIGAMES_TEST_MOD_ARCHIVE").unwrap());
    let fixture = Fixture::valheim("real");
    let game = fixture.root.join("Skyrim Special Edition");
    let user = fixture.root.join("prefix/pfx/drive_c/users/steamuser");
    let settings = user.join("Documents/My Games/Skyrim Special Edition");
    for folder in [&game.join("Data"), &settings, &user.join("AppData/Local")] {
        fs::create_dir_all(folder).unwrap();
    }
    fs::write(game.join("SkyrimSE.exe"), b"MZ").unwrap();
    fs::write(settings.join("Skyrim.ini"), b"[General]\r\n").unwrap();
    fs::write(fixture.root.join("prefix/pfx/system.reg"), b"fixture").unwrap();
    let context = json!({
        "language": "pt-BR", "directory": game, "native_game": false, "game_name": "Skyrim Special Edition",
        "executable": game.join("SkyrimSE.exe"), "prefix": fixture.root.join("prefix"),
    });

    let mut svc = Service::new().unwrap();
    let mut slowest = Duration::ZERO;
    let mut view = |svc: &mut Service, step: &str| {
        let asked = Instant::now();
        let view = call_view(svc, &fixture.host, &context);
        eprintln!("TIMING view, {step}: {:.1}s", asked.elapsed().as_secs_f64());
        slowest = slowest.max(asked.elapsed());
        view
    };
    view(&mut svc, "empty");
    let game_id = svc.state.active_game_id.clone().unwrap();
    let shown = svc.rt.block_on(api::get_game(&game_id)).unwrap().unwrap();
    let library = std::path::PathBuf::from(shown.mods_dir.unwrap());
    let downloads = library.parent().unwrap().join("downloads/partial/one");
    fs::create_dir_all(&downloads).unwrap();
    let received = downloads.join(archive.file_name().unwrap());
    fs::hard_link(&archive, &received).unwrap();
    let start = Instant::now();
    svc.rt.block_on(api::import_archive(&game_id, received.to_str().unwrap())).unwrap();
    eprintln!("TIMING import: {:.1}s", start.elapsed().as_secs_f64());
    view(&mut svc, "in the list");
    let mod_id = svc.rt.block_on(api::get_game(&game_id)).unwrap().unwrap().mods[0].id.clone();
    let run = |svc: &mut Service, view: &mut dyn FnMut(&mut Service, &str) -> View, action: String, value: Option<&str>| {
        let start = Instant::now();
        let asked = json!({ "host": fixture.host, "request": { "context": context, "action": { "id": action, "value": value } } });
        let job = svc.handle("native.action", asked).unwrap()["job"].as_u64().unwrap();
        let mut last = String::new();
        loop {
            let status = svc.handle("job.inspect", json!({ "id": job })).unwrap();
            let phase = status["progress"]["phase"].to_string();
            if phase != last {
                eprintln!("TIMING {action} {phase} at {:.1}s", start.elapsed().as_secs_f64());
                last = phase;
                view(svc, "during the job");
            }
            if status["done"] == true {
                assert!(status["error"].is_null(), "{status}");
                break;
            }
            std::thread::sleep(Duration::from_millis(200));
        }
        eprintln!("TIMING {action}: {:.1}s", start.elapsed().as_secs_f64());
        view(svc, "after the job");
    };
    run(&mut svc, &mut view, format!("mods.install.{}", safe_id(&mod_id)), None);
    let item = svc.rt.block_on(api::get_game(&game_id)).unwrap().unwrap().mods.remove(0);
    assert!(item.installed && item.enabled);
    view(&mut svc, "installed");
    // What does not change is neither extracted nor written again.
    let small = library.parent().unwrap().join("downloads/partial/one/small.zip");
    let mut writer = zip::ZipWriter::new(fs::File::create(&small).unwrap());
    writer.start_file("sound/voice/small.esp/type/line.fuz", zip::write::FileOptions::default()).unwrap();
    std::io::Write::write_all(&mut writer, b"voice").unwrap();
    writer.finish().unwrap();
    svc.rt.block_on(api::import_archive(&game_id, small.to_str().unwrap())).unwrap();
    let small = svc.rt.block_on(api::get_game(&game_id)).unwrap().unwrap().mods.pop().unwrap();
    run(&mut svc, &mut view, format!("mods.install.{}", safe_id(&small.id)), None);
    run(&mut svc, &mut view, format!("mods.remove.{}", safe_id(&small.id)), None);
    run(&mut svc, &mut view, format!("mods.remove.{}", safe_id(&mod_id)), None);
    assert!(slowest < Duration::from_secs(20), "{slowest:?}");
    assert!(archive.is_file());
}
