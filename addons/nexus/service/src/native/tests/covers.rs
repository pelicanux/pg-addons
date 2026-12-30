use super::*;

fn covers(svc: &mut Service, fixture: &Fixture, language: &str, games: Value) -> Vec<Value> {
    let answer = svc
        .handle(
            "native.covers",
            json!({ "host": fixture.host, "request": { "language": language, "games": games } }),
        )
        .unwrap();
    answer["actions"].as_array().unwrap().clone()
}

#[test]
fn only_games_with_mods_turned_on_have_the_button_on_their_covers() {
    let fixture = Fixture::valheim("covers");
    let mut svc = Service::new().unwrap();
    let folder = fixture.game["directory"].clone();
    let games = json!([
        { "id": "other", "directory": fixture.root },
        { "id": "without folder", "directory": null },
        { "id": "inside", "directory": fixture.root.join("FakeValheim/valheim_Data") },
    ]);
    assert!(covers(&mut svc, &fixture, "en", games.clone()).is_empty(), "no list of mods yet");

    let archive = fixture.archive("One", "plugins/One.dll");
    add_to_list(&mut svc, &fixture.host, &fixture.game, &archive);
    assert!(covers(&mut svc, &fixture, "en", games.clone()).is_empty(), "nothing is installed");

    let list = fixture.root.join("components/addons/nexus/library.json");
    let mut set = |installed: bool, enabled: bool| {
        let mut saved: Value = serde_json::from_slice(&fs::read(&list).unwrap()).unwrap();
        // The list may have games recovered from the copies of other tests.
        let games = saved["games"].as_array_mut().unwrap();
        let mine = games.iter_mut().find(|game| game["game"]["directory"] == folder).unwrap();
        let item = &mut mine["mods"][0];
        (item["installed"], item["enabled"]) = (installed.into(), enabled.into());
        fs::write(&list, saved.to_string()).unwrap();
    };
    set(true, false);
    assert!(covers(&mut svc, &fixture, "en", games.clone()).is_empty(), "the mod is off");

    set(true, true);
    let found = covers(&mut svc, &fixture, "en", games);
    let button = json!({
        "game": "inside", "action": "mods.launch.primary", "label": "With mods", "running": false
    });
    assert_eq!(found, [button]);
    let same = json!([{ "id": "same", "directory": folder }]);
    assert_eq!(covers(&mut svc, &fixture, "pt-BR", same)[0]["label"], "Com mods");

    paths::reset_for_test();
    let _ = fs::remove_dir_all(&fixture.root);
}
