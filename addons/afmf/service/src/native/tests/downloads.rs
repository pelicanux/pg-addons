//! The card of the component and what its buttons do, with an origin that is not the network.
use super::*;
use sha2::{Digest, Sha256};
use std::{io::Write, time::Duration};

const DOWNLOAD: &str = "runtime.download.primary";
const CHECK: &str = "runtime.check";
const REPAIR: &str = "runtime.repair";
const REMOVE: &str = "runtime.remove";
const CANCEL: &str = "runtime.cancel";

/// The project publishes this version, with a package that can be installed.
fn publish(desk: &Desk, version: &str) {
    let files = Fixture::new();
    let mut archive = tar::Builder::new(Vec::new());
    let folder = format!("afmf-linux-{version}");
    archive
        .append_dir_all(&folder, files.runtime(version))
        .unwrap();
    let mut package = xz2::write::XzEncoder::new(Vec::new(), 1);
    package.write_all(&archive.into_inner().unwrap()).unwrap();
    let package = package.finish().unwrap();
    let url = url(version);
    let catalog = json!([{
        "tag_name": format!("v{version}"),
        "draft": false,
        "prerelease": false,
        "assets": [{
            "name": format!("{folder}-x86_64.tar.xz"),
            "browser_download_url": url,
            "digest": format!("sha256:{:x}", Sha256::digest(&package)),
        }],
    }]);
    desk.shelf.put(releases::CATALOG, catalog.to_string());
    desk.shelf.put(&url, package);
}

fn in_hub() -> Desk {
    let mut desk = Desk::new();
    desk.context = Context {
        language: "pt-BR".into(),
        ..Default::default()
    };
    desk
}

/// The page after the question that opening it asks by itself.
fn answered(desk: &Desk) -> View {
    for _ in 0..400 {
        let view = desk.view();
        if view.refresh_ms.is_none() {
            return view;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("the check did not finish");
}

fn start(desk: &Desk, id: &str) -> u64 {
    let request = json!({"context": desk.context, "action": {"id": id, "value": null}});
    let answer = desk.call("native.action", request).unwrap();
    answer["job"].as_u64().unwrap()
}

fn assert_shows(view: &View, texts: &[&str]) {
    let page = management(view);
    for text in texts {
        assert!(page.contains(text), "{text} is not in {page}");
    }
}

#[test]
fn opening_the_hub_asks_for_the_version_once_and_a_game_does_not_ask() {
    let desk = Desk::new();
    publish(&desk, "1.4.0");
    desk.view();
    assert_eq!(desk.shelf.asked("releases"), 0);

    let desk = in_hub();
    publish(&desk, "1.4.0");
    desk.shelf.hold(true);
    assert!(desk.view().refresh_ms.is_some());
    desk.shelf.hold(false);
    let view = answered(&desk);
    assert_shows(&view, &["Não instalado", "Disponível: 1.4.0", "\"Baixar\""]);
    desk.view();
    assert_eq!(desk.shelf.asked("releases"), 1);
}

#[test]
fn a_silent_origin_is_told_without_inventing_a_version() {
    let desk = in_hub();
    desk.files.runtime("1.3.1");
    desk.view();
    let view = answered(&desk);
    assert_shows(&view, &["Instalado", "não foi possível verificar agora"]);
    assert!(!offers(&view, DOWNLOAD));
    let refused = desk.act(CHECK, None).unwrap_err();
    assert_eq!(refused, Text::new("pt-BR").get("error_check"));
}

#[test]
fn the_component_is_downloaded_updated_repaired_and_removed() {
    let desk = in_hub();
    publish(&desk, "1.4.0");
    answered(&desk);
    desk.act(DOWNLOAD, None).unwrap();
    let view = desk.view();
    assert_shows(&view, &["Em dia", "Versão 1.4.0", "Pronto"]);
    assert!(!offers(&view, DOWNLOAD));

    publish(&desk, "1.5.0");
    desk.act(CHECK, None).unwrap();
    let view = desk.view();
    assert_shows(&view, &["Instalada: 1.4.0", "Atualizar para 1.5.0"]);

    // The repair keeps the version, which is no longer the one of the catalog.
    let library = desk.files.0.join("afmf/versions/1.4.0/libafmf-linux.so");
    let extra = library.with_file_name("extra");
    fs::write(&extra, "changed").unwrap();
    desk.act(REPAIR, None).unwrap();
    assert!(library.is_file() && !extra.exists());
    assert_shows(&desk.view(), &["Instalada: 1.4.0"]);

    desk.act(DOWNLOAD, None).unwrap();
    let view = desk.view();
    assert_shows(&view, &["Em dia", "Versão 1.5.0"]);
    assert!(offers(&view, "runtime.select.1.4.0"));
    desk.act(REMOVE, None).unwrap();
    assert_shows(&desk.view(), &["Instalada: 1.4.0"]);
    desk.act(REMOVE, None).unwrap();
    assert_shows(&desk.view(), &["Não instalado"]);
}

#[test]
fn incomplete_files_are_repaired_in_their_place() {
    let desk = in_hub();
    publish(&desk, "1.4.0");
    answered(&desk);
    desk.act(DOWNLOAD, None).unwrap();
    let library = desk.files.0.join("afmf/versions/1.4.0/libafmf-linux.so");
    fs::remove_file(&library).unwrap();
    let view = desk.view();
    assert_shows(&view, &["Arquivos incompletos"]);
    assert!(offers(&view, REPAIR) && offers(&view, REMOVE) && !offers(&view, DOWNLOAD));
    desk.act(REPAIR, None).unwrap();
    assert!(library.is_file());
    assert_shows(&desk.view(), &["Em dia"]);
}

#[test]
fn a_failure_stays_in_the_card_and_keeps_what_was_there() {
    let desk = in_hub();
    desk.files.runtime("1.3.1");
    publish(&desk, "1.4.0");
    answered(&desk);
    let t = Text::new("pt-BR");
    desk.shelf.put(&url("1.4.0"), "other");
    let refused = desk.act(DOWNLOAD, None).unwrap_err();
    assert_eq!(refused, t.get("error_package"));
    let view = desk.view();
    assert_shows(&view, &["Falhou", "Tentar de novo", t.get("error_package")]);
    assert_eq!(component::current(&desk.files.0), "1.3.1");

    // A repair is verified in the same way.
    publish(&desk, "1.4.0");
    desk.act(DOWNLOAD, None).unwrap();
    let library = desk.files.0.join("afmf/versions/1.4.0/libafmf-linux.so");
    let original = fs::read(&library).unwrap();
    desk.shelf.put(&url("1.4.0"), "other");
    let refused = desk.act(REPAIR, None).unwrap_err();
    assert_eq!(refused, t.get("error_package"));
    assert_eq!(fs::read(&library).unwrap(), original);

    desk.shelf.clear();
    let refused = desk.act(REPAIR, None).unwrap_err();
    assert_eq!(refused, t.get("error_download"));
    assert!(component::state(&desk.files.0).unwrap().ready);

    publish(&desk, "1.4.0");
    desk.act(REPAIR, None).unwrap();
    assert_shows(&desk.view(), &["Em dia", "Versão 1.4.0"]);
}

#[test]
fn a_download_shows_its_progress_and_can_be_stopped() {
    let desk = in_hub();
    desk.files.runtime("1.3.1");
    publish(&desk, "1.4.0");
    answered(&desk);
    desk.shelf.hold(true);
    let job = start(&desk, DOWNLOAD);
    let status = || desk.call("job.inspect", json!({"id": job})).unwrap();
    while status()["progress"]["downloaded"].as_u64().unwrap_or(0) == 0 {
        std::thread::sleep(Duration::from_millis(2));
    }
    assert_eq!(status()["cancel"], CANCEL);
    let view = desk.view();
    assert!(view.refresh_ms.is_some());
    assert_shows(&view, &["Baixando"]);
    // Nothing else starts meanwhile.
    let busy = desk.act("runtime.remove.1.3.1", None).unwrap_err();
    assert_eq!(busy, Text::new("pt-BR").get("error_busy"));

    assert!(desk.act(CANCEL, None).unwrap().is_null());
    while status()["done"] != true {
        std::thread::sleep(Duration::from_millis(2));
    }
    let view = desk.view();
    assert_shows(&view, &["Cancelado", "Atualizar para 1.4.0"]);
    assert_eq!(component::current(&desk.files.0), "1.3.1");
    let left = fs::read_dir(desk.files.0.join("afmf/versions")).unwrap();
    assert_eq!(left.count(), 1);
}
