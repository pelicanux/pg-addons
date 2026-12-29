use super::*;
use crate::native::tests::{add_to_list, call_action, call_view, finish_job, Fixture};
use peligames_addon_kit::native_ui::View;

fn review(view: &View) -> bool {
    serde_json::to_string(view).unwrap().contains("\"install.review.close\"")
}

fn game(svc: &Service) -> GameView {
    let id = svc.state.active_game_id.clone().unwrap();
    svc.rt.block_on(api::get_game(&id)).unwrap().unwrap()
}

#[test]
fn a_simple_file_of_yours_is_installed_as_soon_as_it_is_chosen() {
    let fixture = Fixture::valheim("direct");
    let mut svc = Service::new().unwrap();
    let archive = fixture.archive("Alfa", "plugins/Alfa.dll");
    let status = finish_job(&mut svc, &fixture.host, &fixture.game, "mods.import", &archive);
    assert!(status["error"].is_null(), "{status}");
    let game = game(&svc);
    assert!(game.mods.len() == 1 && game.mods[0].installed && game.mods[0].enabled);
    assert!(svc.state.install_sequence.is_none());
    assert!(!review(&call_view(&mut svc, &fixture.host, &fixture.game)));
}

#[test]
fn a_file_that_cannot_be_installed_stays_in_the_list_with_the_reason() {
    let fixture = Fixture::valheim("kept");
    let mut svc = Service::new().unwrap();
    let archive = fixture.archive("Gama", "document.xyz");
    finish_job(&mut svc, &fixture.host, &fixture.game, "mods.import", &archive);
    let view = call_view(&mut svc, &fixture.host, &fixture.game);
    let game = game(&svc);
    assert!(game.mods.len() == 1 && !game.mods[0].installed);
    assert!(view.notice.as_deref().is_some_and(|note| note.starts_with("O mod está na lista")));
}

#[test]
fn whatever_has_to_be_decided_still_opens_the_review() {
    let fixture = Fixture::valheim("review");
    let mut svc = Service::new().unwrap();
    call_view(&mut svc, &fixture.host, &fixture.game);
    let installer = "<config><moduleName>Beta</moduleName><installSteps order=\"Explicit\"><installStep name=\"A\">\
        <optionalFileGroups order=\"Explicit\"><group name=\"G\" type=\"SelectExactlyOne\"><plugins order=\"Explicit\">\
        <plugin name=\"One\"><description/><files><file source=\"One.dll\" destination=\"plugins/One.dll\"/></files>\
        <typeDescriptor><type name=\"Optional\"/></typeDescriptor></plugin>\
        <plugin name=\"Two\"><description/><files><file source=\"Two.dll\" destination=\"plugins/Two.dll\"/></files>\
        <typeDescriptor><type name=\"Optional\"/></typeDescriptor></plugin>\
        </plugins></group></optionalFileGroups></installStep></installSteps></config>";
    let archive = fixture.archive_with("Beta", &[("fomod/ModuleConfig.xml", installer), ("One.dll", "1"), ("Two.dll", "2")]);
    finish_job(&mut svc, &fixture.host, &fixture.game, "mods.import", &archive);
    assert!(review(&call_view(&mut svc, &fixture.host, &fixture.game)), "options to choose");
    call_action(&mut svc, &fixture.host, &fixture.game, CLOSE, None);

    let archive = fixture.archive("Alfa", "plugins/Alfa.dll");
    let id = add_to_list(&mut svc, &fixture.host, &fixture.game, &archive);
    let game = game(&svc);
    let item = game.mods.iter().find(|item| item.name.contains("Alfa")).unwrap();
    assert!(svc.rt.block_on(nothing_to_decide(&game, item)));
    let mut unverified = item.clone();
    unverified.requirements.complete = false;
    assert!(!svc.rt.block_on(nothing_to_decide(&game, &unverified)), "requirements that could not be checked");
    let mut needy = item.clone();
    needy.requirements.items.push(
        serde_json::from_value(json!({
            "name": "Lib", "notes": "", "kind": "nexus",
            "url": format!("https://www.nexusmods.com/{}/mods/9", effective_domain(&game)),
        }))
        .unwrap(),
    );
    assert!(!svc.rt.block_on(nothing_to_decide(&game, &needy)), "a missing requirement");
    let mut disabled = item.clone();
    disabled.installed = true;
    assert!(!svc.rt.block_on(nothing_to_decide(&game, &disabled)), "already installed");

    // The same path already belongs to the game.
    let plan = svc.rt.block_on(api::plan_mod(&id, &item.id, None)).unwrap();
    let target = std::path::Path::new(&plan.resolved_files[0].1);
    std::fs::create_dir_all(target.parent().unwrap()).unwrap();
    std::fs::write(target, b"original").unwrap();
    assert!(!svc.rt.block_on(nothing_to_decide(&game, item)), "a file of the game would be replaced");
}
