//! The card of the recorder and what its buttons do, without the network or a real package.
use super::*;
use peligames_addon_kit::managed::Shelf;
use peligames_gpu_screen_recorder::capture_runtime::URL;
use std::sync::Arc;

const DOWNLOAD: &str = "runtime.download.primary";
const REPAIR: &str = "runtime.repair";
const REMOVE: &str = "runtime.remove";
const CANCEL: &str = "runtime.cancel";

/// A computer without a recorder and an origin that has the package.
fn missing() -> (Fixture, Arc<Shelf>) {
    let mut fixture = Fixture::new();
    fixture.recorder(false, false);
    let shelf = Arc::new(Shelf::default());
    shelf.put(URL, "package");
    fixture.service.recorder.origin = shelf.clone();
    (fixture, shelf)
}

fn management(fixture: &Fixture) -> String {
    json(find(&fixture.view(), "management"))
}

fn offers(fixture: &Fixture, id: &str) -> bool {
    management(fixture).contains(&format!("\"id\":\"{id}\""))
}

/// What the page says when this version is on the disk.
fn stored(fixture: &Fixture, version: Option<&str>, usable: bool) {
    fixture.recorder(usable, usable);
    fixture.service.native.runtime.answer(Ok(RuntimeStatus {
        installed: usable,
        stored: version.map(Into::into),
        version: "6.1.4",
        source: "",
        bytes: 43_000_000,
        directory: fixture.profile.root.to_string_lossy().into_owned(),
    }));
}

fn finish(fixture: &Fixture, id: &str) -> Result<(), String> {
    let job = json!({"id": fixture.act(id, None).unwrap()["job"]});
    loop {
        let call = fixture
            .profile
            .call(&fixture.service, "job.inspect", job.clone());
        let state = call.unwrap();
        if state["done"] == true {
            return state["error"].as_str().map_or(Ok(()), |e| Err(e.into()));
        }
        std::thread::yield_now();
    }
}

#[test]
fn the_card_tells_which_recorder_is_stored_without_inventing_an_origin() {
    let fixture = Fixture::new();
    stored(&fixture, None, false);
    let page = management(&fixture);
    assert!(page.contains("Não instalado") && page.contains("\"Baixar\""));
    let fixed = "Versão 6.1.4 · definida por esta versão do add-on";
    assert!(page.contains(fixed) && !page.contains("Disponível"));
    assert!(!offers(&fixture, "runtime.check") && !offers(&fixture, REMOVE));

    stored(&fixture, Some("6.1.3"), false);
    let page = management(&fixture);
    assert!(page.contains("Instalada: 6.1.3") && page.contains("Atualizar para 6.1.4"));

    stored(&fixture, Some("6.1.4"), false);
    assert!(management(&fixture).contains("Arquivos incompletos"));
    assert!(offers(&fixture, REPAIR) && !offers(&fixture, DOWNLOAD));

    stored(&fixture, Some("6.1.4"), true);
    let page = management(&fixture);
    assert!(page.contains("Instalado") && page.contains(fixed));
    assert!(page.contains("41,0 MB · pacote portátil"));
    assert!(!offers(&fixture, DOWNLOAD) && offers(&fixture, REPAIR) && offers(&fixture, REMOVE));
}

#[test]
fn a_recorder_of_the_system_is_enough_and_the_other_one_is_optional() {
    let fixture = Fixture::new();
    stored(&fixture, None, false);
    fixture.service.native.support.answer(Ok(CaptureSupport {
        installed: true,
        ipc: true,
        portal: true,
        monitors: Vec::new(),
        executable: Some("/usr/bin/gpu-screen-recorder".into()),
    }));
    let page = management(&fixture);
    assert!(page.contains("Do sistema") && page.contains("/usr/bin/gpu-screen-recorder"));
    assert!(page.contains("Usar a versão do PeliGames") && offers(&fixture, DOWNLOAD));
}

#[test]
fn a_finished_download_continues_to_the_capture_tab() {
    let (mut fixture, _shelf) = missing();
    fixture.service.recorder.install = |package, _, active| {
        assert!(package == b"package" && !active());
        Ok(())
    };
    finish(&fixture, DOWNLOAD).unwrap();
    fixture.recorder(true, true);
    let view = fixture.view();
    assert_eq!(view.select_category.as_deref(), Some("capture"));
    assert!(management(&fixture).contains("Pronto"));
    // An old page has nothing left to get, and a repair stays in the page.
    assert!(fixture.act(DOWNLOAD, None).unwrap().is_null());
    finish(&fixture, REPAIR).unwrap();
    fixture.recorder(true, true);
    assert!(fixture.view().select_category.is_none());
}

#[test]
fn a_failure_stays_in_the_card_with_the_technical_detail_behind_an_icon() {
    let (fixture, shelf) = missing();
    let t = Text::new("pt-BR");
    // The real installation refuses a package with another SHA-256 before writing anything.
    let refused = finish(&fixture, DOWNLOAD).unwrap_err();
    assert_eq!(refused, t.get("install_failed"));
    fixture.recorder(false, false);
    let page = management(&fixture);
    assert!(page.contains("Falhou") && page.contains("Tentar de novo"));
    assert!(page.contains(&refused) && page.contains("SHA-256"));
    assert!(!fixture.profile.root.join("components/CaptureRuntime").exists());

    shelf.clear();
    let refused = finish(&fixture, DOWNLOAD).unwrap_err();
    assert_eq!(refused, t.get("download_failed"));
}

#[test]
fn a_download_can_be_stopped_until_the_installation_starts() {
    let (mut fixture, shelf) = missing();
    fixture.service.recorder.install = |_, _, _| panic!("must not install");
    shelf.hold(true);
    let job = json!({"id": fixture.act(DOWNLOAD, None).unwrap()["job"]});
    let status = || {
        let call = fixture
            .profile
            .call(&fixture.service, "job.inspect", job.clone());
        call.unwrap()
    };
    while status()["progress"]["downloaded"].as_u64().unwrap_or(0) == 0 {
        std::thread::yield_now();
    }
    assert_eq!(status()["cancel"], CANCEL);
    let view = fixture.view();
    assert_eq!(view.refresh_ms, Some(BUSY_REFRESH_MS));
    let page = json(find(&view, "management"));
    // The card already tells what is running.
    assert!(page.contains("Baixando") && !page.contains("Espere terminar"));
    assert!(fixture.act(REMOVE, None).is_err());

    assert!(fixture.act(CANCEL, None).unwrap().is_null());
    while status()["done"] != true {
        std::thread::yield_now();
    }
    assert!(status()["error"].is_null());
    let page = management(&fixture);
    assert!(page.contains("Cancelado") && page.contains("\"Baixar\""));
}
