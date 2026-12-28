//! The card of the component and what its buttons do, with an origin that is not the network.
use super::{hides, shows, tab, Host};
use crate::native::Text;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::PathBuf,
    time::{Duration, Instant},
};

const CATALOG: &str = "https://api.github.com/repos/eugeniosegala/MAKO/releases?per_page=50";
const PAGE: &str = "management";
const DOWNLOAD: &str = "runtime.download.primary";
const CHECK: &str = "runtime.check";
const REPAIR: &str = "runtime.repair";
const REMOVE: &str = "runtime.remove";
const CANCEL: &str = "runtime.cancel";

fn url(version: &str) -> String {
    format!("https://github.com/eugeniosegala/MAKO/releases/download/render-v{version}/MAKO-Renderer-v{version}-linux.tar.xz")
}

/// The project publishes this version, with a package that can be installed.
fn publish(host: &Host, version: &str) {
    let files = super::Fixture::new();
    let compressed = xz2::write::XzEncoder::new(Vec::new(), 1);
    let mut archive = tar::Builder::new(compressed);
    archive.append_dir_all("", files.runtime()).unwrap();
    let package = archive.into_inner().unwrap().finish().unwrap();
    let catalog = json!([{
        "tag_name": format!("render-v{version}"),
        "draft": false,
        "prerelease": false,
        "assets": [{
            "name": format!("MAKO-Renderer-v{version}-linux.tar.xz"),
            "browser_download_url": url(version),
            "digest": format!("sha256:{:x}", Sha256::digest(&package)),
        }],
    }]);
    host.shelf.put(CATALOG, catalog.to_string());
    host.shelf.put(&url(version), package);
}

fn in_hub() -> Host {
    let mut host = Host::new();
    host.context = json!({"language": "pt-BR", "directory": null, "native_game": false});
    host
}

fn library(host: &Host, version: &str) -> PathBuf {
    let folder = host.files.0.join("mako/versions").join(version);
    folder.join("lib/libmako-render.so")
}

fn wait(until: impl Fn() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(20);
    while !until() {
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(2));
    }
}

/// Opens the page and waits for the question that it asks by itself.
fn answered(host: &Host) {
    wait(|| host.view().refresh_ms.is_none());
}

fn is_offered(host: &Host, id: &str) -> bool {
    tab(&host.view(), PAGE).contains(&format!("\"id\":\"{id}\""))
}

#[test]
fn opening_the_hub_asks_for_the_version_once_and_a_game_does_not_ask() {
    let host = Host::new();
    publish(&host, "5.1.0");
    host.view();
    assert_eq!(host.shelf.asked("releases"), 0);

    let host = in_hub();
    publish(&host, "5.1.0");
    host.shelf.hold(true);
    assert!(host.view().refresh_ms.is_some());
    host.shelf.hold(false);
    answered(&host);
    shows(&host.view(), PAGE, &["Não instalado", "Disponível: 5.1.0"]);
    assert_eq!(host.shelf.asked("releases"), 1);

    let mut silent = in_hub();
    silent.files.runtime();
    answered(&silent);
    let told = ["Instalado", "não foi possível verificar agora"];
    shows(&silent.view(), PAGE, &told);
    let refused = silent.act(CHECK, "").unwrap_err();
    assert_eq!(refused, Text::new("pt-BR").get("failure.network"));
}

#[test]
fn the_component_is_downloaded_updated_repaired_and_removed() {
    let mut host = Host::new();
    publish(&host, "5.1.0");
    host.act(DOWNLOAD, "").unwrap();
    // The game that asked for it comes next, once.
    let view = host.view();
    assert_eq!(view.select_category.as_deref(), Some("game"));
    shows(&host.view(), PAGE, &["Em dia", "Versão 5.1.0", "Pronto"]);
    assert_eq!(host.view().select_category, None);
    assert!(!is_offered(&host, DOWNLOAD));
    assert!(host.act(DOWNLOAD, "").unwrap().is_null());

    publish(&host, "5.2.0");
    host.act(CHECK, "").unwrap();
    let update = ["Instalada: 5.1.0", "Atualizar para 5.2.0"];
    shows(&host.view(), PAGE, &update);

    // The repair keeps the version, which is no longer the one of the catalog.
    let old = library(&host, "5.1.0");
    fs::write(&old, "changed").unwrap();
    host.act(REPAIR, "").unwrap();
    assert_eq!(fs::read(&old).unwrap(), b"fixture");
    shows(&host.view(), PAGE, &update);

    host.act(DOWNLOAD, "").unwrap();
    let view = host.view();
    assert_eq!(view.select_category, None);
    let kept = ["Em dia", "Versão 5.2.0", "runtime.version.remove:5.1.0"];
    shows(&view, PAGE, &kept);
    host.act(REMOVE, "").unwrap();
    shows(&host.view(), PAGE, &["Não instalado"]);
    assert!(!old.exists());
}

#[test]
fn a_version_that_is_stored_is_put_in_use_without_a_download() {
    let mut host = Host::downloaded();
    publish(&host, "5.1.0");
    host.act(CHECK, "").unwrap();
    let versions = host.files.0.join("mako/versions");
    fs::rename(versions.join("5.0.0"), versions.join("5.1.0")).unwrap();
    host.files.runtime();
    host.act(DOWNLOAD, "").unwrap();
    assert_eq!(host.shelf.asked(&url("5.1.0")), 0);
    shows(&host.view(), PAGE, &["Em dia", "Versão 5.1.0"]);
}

#[test]
fn incomplete_files_are_repaired_in_their_place() {
    let mut host = in_hub();
    publish(&host, "5.1.0");
    answered(&host);
    host.act(DOWNLOAD, "").unwrap();
    let library = library(&host, "5.1.0");
    fs::remove_file(&library).unwrap();
    shows(&host.view(), PAGE, &["Arquivos incompletos", "5.1.0"]);
    assert!(is_offered(&host, REPAIR) && !is_offered(&host, DOWNLOAD));
    host.act(REPAIR, "").unwrap();
    assert!(library.is_file());
    shows(&host.view(), PAGE, &["Em dia"]);
}

#[test]
fn a_failure_stays_in_the_card_and_keeps_what_was_there() {
    let mut host = in_hub();
    host.files.runtime();
    publish(&host, "5.1.0");
    answered(&host);
    let t = Text::new("pt-BR");
    host.shelf.put(&url("5.1.0"), "other");
    let refused = host.act(DOWNLOAD, "").unwrap_err();
    assert_eq!(refused, t.get("failure.package"));
    let told = ["Falhou", "Tentar de novo", refused.as_str()];
    shows(&host.view(), PAGE, &told);

    // A repair is verified in the same way.
    publish(&host, "5.1.0");
    host.act(DOWNLOAD, "").unwrap();
    host.shelf.put(&url("5.1.0"), "other");
    let refused = host.act(REPAIR, "").unwrap_err();
    assert_eq!(refused, t.get("failure.package"));
    let installed = library(&host, "5.1.0");
    assert_eq!(fs::read(&installed).unwrap(), b"fixture");

    host.shelf.clear();
    let refused = host.act(REPAIR, "").unwrap_err();
    assert_eq!(refused, t.get("failure.network"));
    assert!(installed.is_file());

    publish(&host, "5.1.0");
    host.act(REPAIR, "").unwrap();
    shows(&host.view(), PAGE, &["Em dia", "Versão 5.1.0"]);
    hides(&host.view(), PAGE, &["Falhou"]);
}

#[test]
fn a_download_shows_its_progress_and_can_be_stopped() {
    let host = in_hub();
    host.files.runtime();
    publish(&host, "5.1.0");
    answered(&host);
    host.shelf.hold(true);
    let action = json!({"id": DOWNLOAD, "value": null});
    let request = json!({"context": host.context, "action": action});
    let answer = host.call("native.action", request).unwrap();
    assert_eq!(answer["refresh"], true);
    let status = || -> Value {
        let request = json!({"id": answer["job"]});
        host.call("job.inspect", request).unwrap()
    };
    wait(|| status()["progress"]["downloaded"].as_u64() > Some(0));
    assert_eq!(status()["cancel"], CANCEL);
    assert!(host.view().refresh_ms.is_some());
    shows(&host.view(), PAGE, &["Baixando"]);

    let action = json!({"id": CANCEL, "value": null});
    let request = json!({"context": host.context, "action": action});
    assert!(host.call("native.action", request).unwrap().is_null());
    wait(|| status()["done"] == true);
    let told = ["Cancelado", "Instalada: 5.0.0", "Atualizar para 5.1.0"];
    shows(&host.view(), PAGE, &told);
    let left = fs::read_dir(host.files.0.join("mako/versions")).unwrap();
    assert_eq!(left.count(), 1);
}
