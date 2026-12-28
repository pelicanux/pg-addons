//! "Gerenciar" with releases that are not on the network.
use super::*;
use peligames_addon_kit::managed::Shelf;
use peligames_dlssnr_mochizuki::backend_source::page_url;
use sha2::{Digest, Sha256};
use std::{
    fs,
    sync::atomic::{AtomicU32, Ordering},
    time::{Duration, Instant},
};

const DOWNLOAD: &str = "runtime.download.primary";
const CHECK: &str = "runtime.check";
const REPAIR: &str = "runtime.repair";
const REMOVE: &str = "runtime.remove";
const CANCEL: &str = "runtime.cancel";

struct Page {
    base: PathBuf,
    root: PathBuf,
    service: Service,
    shelf: Arc<Shelf>,
    context: Value,
}

impl Drop for Page {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.base);
    }
}

fn url(version: &str, bits: &str) -> String {
    format!("https://gitlab.com/packages/{version}/linux{bits}.tar.gz")
}

fn package(version: &str) -> Vec<u8> {
    let encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    let mut archive = tar::Builder::new(encoder);
    for name in [
        "install.sh",
        "model-tools/extract_model.sh",
        "dlssnr-amd/a.spv",
    ] {
        let mut header = tar::Header::new_gnu();
        header.set_size(version.len() as u64);
        header.set_mode(0o644);
        header.set_cksum();
        let content = version.as_bytes();
        archive.append_data(&mut header, name, content).unwrap();
    }
    archive.into_inner().unwrap().finish().unwrap()
}

impl Page {
    fn in_hub() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let name = format!("peligames-mochi-manage-{}-{number}", std::process::id());
        let base = std::env::temp_dir().join(name);
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(&base).unwrap();
        let shelf = Arc::new(Shelf::default());
        let mut service = Service::new().unwrap();
        service.native.origin = shelf.clone();
        Self {
            root: base.join("backend"),
            base,
            service,
            shelf,
            context: json!({"native_game": false, "language": "pt-BR"}),
        }
    }

    /// The backend and the model, already in use.
    fn configured(version: &str) -> Self {
        let page = Self::in_hub();
        page.publish(&[version]);
        page.act(DOWNLOAD).unwrap();
        fs::write(page.file("dlssnr-amd/dlssnr.bin"), "model").unwrap();
        page
    }

    fn file(&self, name: &str) -> PathBuf {
        self.root.join("rdna4/64").join(name)
    }

    /// The project has these versions, the newest first, each one with its SHA-256.
    fn publish(&self, versions: &[&str]) {
        let releases = versions.iter().map(|version| {
            let links = [("64", "x86_64"), ("32", "i686")].map(|(bits, cpu)| {
                let (url, content) = (url(version, bits), package(version));
                self.shelf.sum(&url, format!("{:x}", Sha256::digest(&content)));
                self.shelf.put(&url, content);
                json!({"name": format!("DLSSNR-AMD-Vulkan-Linux-{version}-{cpu}.tar.gz"), "url": url})
            });
            json!({"tag_name": format!("v{version}"), "assets": {"links": links}})
        });
        let releases = Value::from_iter(releases);
        self.shelf.put(&page_url(1), releases.to_string());
    }

    fn call(&self, method: &str, request: Value) -> Result<Value, RpcError> {
        let host = json!({"component_directory": self.root});
        let call = json!({"host": host, "request": request});
        self.service.handle(method, call)
    }

    fn start(&self, id: &str) -> Result<Value, RpcError> {
        let action = json!({"id": id, "value": null});
        let request = json!({"context": self.context, "action": action});
        self.call("native.action", request)
    }

    fn job(&self, answer: &Value) -> Value {
        let request = json!({"id": answer["job"]});
        self.call("job.inspect", request).unwrap()
    }

    /// Waits for the end of what the button started.
    fn act(&self, id: &str) -> Result<(), String> {
        let answer = self.start(id).map_err(|error| error.message)?;
        if answer["job"].is_null() {
            return Ok(());
        }
        wait(|| self.job(&answer)["done"] == true);
        let error = self.job(&answer)["error"].as_str().map(str::to_owned);
        error.map_or(Ok(()), Err)
    }

    fn view(&self) -> Value {
        let request = json!({"context": self.context, "action": null});
        self.call("native.view", request).unwrap()
    }

    fn management(&self) -> String {
        let view = self.view();
        let pages = view["categories"].as_array().unwrap();
        let page = pages.iter().find(|page| page["id"] == "management");
        page.unwrap().to_string()
    }

    fn shows(&self, expected: &[&str]) {
        let page = self.management();
        for text in expected {
            assert!(page.contains(text), "{text} is not in {page}");
        }
    }

    fn offers(&self, id: &str) -> bool {
        self.management().contains(&format!("\"id\":\"{id}\""))
    }
}

fn wait(until: impl Fn() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(20);
    while !until() {
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(2));
    }
}

#[test]
fn both_languages_have_the_same_keys() {
    let (pt, en) = (Text::new("pt-BR"), Text::new("en"));
    assert!(pt.1.keys().eq(en.1.keys()));
}

#[test]
fn only_the_hub_asks_for_the_version_by_itself() {
    let mut page = Page::configured("0.1.2");
    fs::remove_file(page.root.join("latest-versions.json")).unwrap();
    let asked = page.shelf.asked("releases");
    page.context = json!({"native_game": false, "language": "pt-BR", "game_id": "game"});
    page.shows(&["Instalado", "Instalada: 0.1.2"]);
    assert_eq!(page.shelf.asked("releases"), asked);

    page.context = json!({"native_game": false, "language": "pt-BR"});
    page.view();
    wait(|| page.view()["refresh_ms"].is_null());
    page.shows(&["Em dia", "Versão 0.1.2 · verificado"]);
    assert_eq!(page.shelf.asked("releases"), asked + 1);
}

#[test]
fn the_backend_is_updated_repaired_and_removed() {
    let page = Page::configured("0.1.2");
    page.shows(&["Em dia", "Pronto"]);
    assert!(!page.offers(DOWNLOAD) && page.offers(REPAIR) && page.offers(CHECK));

    page.publish(&["0.1.3", "0.1.2"]);
    page.act(CHECK).unwrap();
    let update = ["Instalada: 0.1.2", "Atualizar para 0.1.3"];
    page.shows(&update);

    // The repair keeps the version in use and the model.
    fs::write(page.file("install.sh"), "changed").unwrap();
    page.act(REPAIR).unwrap();
    assert_eq!(fs::read(page.file("install.sh")).unwrap(), b"0.1.2");
    assert_eq!(
        fs::read(page.file("dlssnr-amd/dlssnr.bin")).unwrap(),
        b"model"
    );
    page.shows(&update);

    page.act(DOWNLOAD).unwrap();
    assert_eq!(fs::read(page.file("install.sh")).unwrap(), b"0.1.3");
    assert_eq!(
        fs::read(page.file("dlssnr-amd/dlssnr.bin")).unwrap(),
        b"model"
    );
    page.shows(&["Em dia", "Versão 0.1.3"]);

    fs::remove_file(page.file("install.sh")).unwrap();
    page.shows(&["Arquivos incompletos"]);
    page.act(REPAIR).unwrap();
    page.shows(&["Em dia"]);

    page.act(REMOVE).unwrap();
    assert!(!page.root.join("rdna4").exists());
    page.shows(&["DLSS NR ainda não está configurado"]);
}

#[test]
fn imported_files_have_no_number_and_the_repair_brings_the_newest() {
    let page = Page::configured("0.1.2");
    fs::write(page.root.join("rdna4/version.txt"), runtime::IMPORTED).unwrap();
    page.shows(&[
        "importada por você",
        "Atualizar para 0.1.2",
        "Trocar os arquivos importados",
    ]);
    page.act(REPAIR).unwrap();
    page.shows(&["Em dia", "Versão 0.1.2"]);
}

#[test]
fn a_file_with_another_sha256_is_refused_and_what_was_there_stays() {
    let page = Page::configured("0.1.2");
    page.publish(&["0.1.3", "0.1.2"]);
    // Only the last one is wrong: nothing of the release may be used.
    page.shelf.put(&url("0.1.3", "32"), package("other"));
    page.shelf.put(&url("0.1.2", "32"), package("other"));
    let refused = Text::new("pt-BR").get("failure_checksum");
    for operation in [DOWNLOAD, REPAIR] {
        // The page knows about the update only after asking.
        page.act(CHECK).unwrap();
        assert_eq!(page.act(operation).unwrap_err(), refused);
        page.shows(&["Falhou", "Tentar de novo", &refused, "Instalada: 0.1.2"]);
        assert_eq!(fs::read(page.file("install.sh")).unwrap(), b"0.1.2");
    }
    page.publish(&["0.1.3", "0.1.2"]);
    page.act(DOWNLOAD).unwrap();
    page.shows(&["Em dia", "Versão 0.1.3"]);

    page.shelf.clear();
    let refused = Text::new("pt-BR").get("failure_network");
    assert_eq!(page.act(REPAIR).unwrap_err(), refused);
    assert!(page.act(CHECK).is_err());
    page.shows(&["não foi possível verificar agora"]);
}

#[test]
fn the_first_download_is_followed_and_stopped_in_the_preparation() {
    let page = Page::in_hub();
    page.publish(&["0.1.2"]);
    page.start(setup::OPEN).unwrap();
    wait(|| page.view()["refresh_ms"].is_null());
    page.shows(&["Não instalado", "Disponível: 0.1.2", "\"Baixar\""]);
    // The preparation has one way to get the backend and the files of the person.
    assert!(!page.offers(CHECK) && !page.offers(REMOVE));

    page.shelf.hold(true);
    // The list of releases also waits, so it is let through first.
    let answer = page.start(DOWNLOAD).unwrap();
    assert_eq!(answer["refresh"], true);
    wait(|| page.shelf.asked("releases") == 2);
    page.shelf.hold(false);
    wait(|| page.job(&answer)["done"] == true);
    page.shows(&["Em dia", "\"Instalado\""]);

    page.act(REMOVE).unwrap();
    page.shelf.hold(true);
    let answer = page.start(DOWNLOAD).unwrap();
    wait(|| page.job(&answer)["cancel"] == CANCEL);
    page.shows(&["Baixando"]);
    // Stopping is possible even while a game is open.
    let action = json!({"id": CANCEL, "value": null});
    let context = json!({"native_game": false, "language": "pt-BR", "running": true});
    let request = json!({"context": context, "action": action});
    assert!(page.call("native.action", request).unwrap().is_null());
    wait(|| page.job(&answer)["done"] == true);
    assert!(page.job(&answer)["error"].is_null());
    page.shows(&["Cancelado", "\"Baixar\""]);
    assert!(!page.root.join("rdna4").exists());
}
