//! What Manage says about each package, from the first download to a failure.
use super::*;
use crate::component::Package;
use std::{
    sync::atomic::Ordering,
    time::{Duration, Instant},
};

const DOWNLOAD: &str = "management.anr.download.primary";
const CHECK: &str = "management.anr.check";
const REPAIR: &str = "management.anr.repair";

impl Host {
    /// Manage in the Hub, without a game.
    fn hub() -> Self {
        let mut host = Self::new();
        host.context.game_id = None;
        host.context.directory = None;
        host
    }

    fn job(&mut self, id: u64) -> Value {
        self.call("job.inspect", json!({"id": id})).unwrap()
    }

    /// Starts an operation and waits until `done` accepts what the job says.
    fn start(&mut self, id: &str, done: impl Fn(&Value) -> bool) -> Value {
        let answer = self.act(id, None).unwrap();
        assert_eq!(answer["refresh"], true);
        let job = answer["job"].as_u64().unwrap();
        self.until(|host| Some(host.job(job)).filter(&done))
    }

    fn until<T>(&mut self, mut found: impl FnMut(&mut Self) -> Option<T>) -> T {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            if let Some(found) = found(self) {
                return found;
            }
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// The card of ANR, once nothing is running.
    fn card(&mut self) -> String {
        let view = self.until(|host| Some(host.view()).filter(|view| view.refresh_ms.is_none()));
        card(&view)
    }

    fn version(&self) -> Option<String> {
        Package::Anr.version(&self.files.root)
    }
}

fn card(view: &View) -> String {
    let page = view.categories.iter().find(|page| page.id == "management");
    serde_json::to_string(&page.unwrap().sections[0].controls[0]).unwrap()
}

fn done(status: &Value) -> bool {
    status["done"] == true
}

#[test]
fn opening_manage_in_the_hub_asks_once_which_version_is_the_newest() {
    let mut host = Host::hub();
    host.source.publish(&["FG-V.2", "FG-V.1"]);
    assert!(card(&host.view()).contains("verificando…"));
    let shown = host.card();
    assert!(
        shown.contains("Não instalado") && shown.contains("Disponível: FG-V.2 · verificado agora")
    );
    assert!(offers(&shown, DOWNLOAD) && !offers(&shown, REPAIR));
    host.files.anr();
    let shown = host.card();
    assert!(shown.contains("Atualização disponível"));
    assert!(shown.contains("Instalada: FG-V.1 · Disponível: FG-V.2"));
    assert!(shown.contains("Atualizar para FG-V.2"));
    assert_eq!(host.source.questions.load(Ordering::Relaxed), 1);

    // The answer is kept for the next time the service opens.
    host.service = Service::with_origin(host.source.clone()).unwrap();
    assert!(card(&host.view()).contains("Disponível: FG-V.2"));
    assert_eq!(host.source.questions.load(Ordering::Relaxed), 1);
}

#[test]
fn a_page_of_a_game_asks_only_when_the_person_does() {
    let mut host = Host::installed();
    host.source.publish(&["FG-V.1"]);
    let view = host.view();
    assert_eq!(view.refresh_ms, None);
    assert!(card(&view).contains("Disponível: ainda não verificada"));
    assert_eq!(host.source.questions.load(Ordering::Relaxed), 0);
    let ended = host.start(CHECK, done);
    assert!(ended["error"].is_null());
    let shown = host.card();
    assert!(shown.contains("Em dia") && shown.contains("verificado agora"));
    assert!(!offers(&shown, DOWNLOAD) && offers(&shown, REPAIR));
}

#[test]
fn an_origin_that_does_not_answer_is_said_and_the_last_version_stays() {
    let mut host = Host::hub();
    host.files.anr();
    let shown = host.card();
    assert!(shown.contains("Instalada: FG-V.1 · Disponível: não foi possível verificar agora"));
    // The Hub does not insist by itself.
    assert_eq!(host.view().refresh_ms, None);
    assert_eq!(host.source.questions.load(Ordering::Relaxed), 1);

    host.source.publish(&["FG-V.1"]);
    host.start(CHECK, done);
    host.source.publish(&[]);
    let ended = host.start(CHECK, done);
    assert!(
        ended["error"]
            .as_str()
            .unwrap()
            .starts_with("Sem resposta do GitHub.")
    );
    let shown = host.card();
    assert!(shown.contains("Em dia") && shown.contains("Versão FG-V.1 · não foi possível"));
}

#[test]
fn a_download_tells_one_progress_for_its_two_files() {
    let mut host = Host::hub();
    host.source.publish(&["FG-V.2"]);
    host.source.deliver(1);
    let half = |status: &Value| {
        let progress = &status["progress"];
        let number = |name: &str| progress[name].as_u64().unwrap_or(0);
        progress["phase"] == "Baixando..." && number("downloaded") * 10 > number("total") * 6
    };
    let status = host.start(DOWNLOAD, half);
    let id = status["id"].as_u64().unwrap();
    assert!(status["progress"]["downloaded"].as_u64() < status["progress"]["total"].as_u64());
    let view = host.view();
    assert!(view.refresh_ms.is_some() && card(&view).contains("\"badge\":\"Baixando\""));
    host.source.deliver(1);
    host.until(|host| Some(host.job(id)).filter(done));
    let shown = host.card();
    assert!(shown.contains("Em dia") && shown.contains("Pronto: os arquivos foram baixados."));
    assert_eq!(host.version().as_deref(), Some("FG-V.2"));
}

#[test]
fn a_repair_brings_the_same_version_and_keeps_the_games() {
    let mut host = Host::installed();
    host.source.publish(&["FG-V.2", "FG-V.1"]);
    host.source.deliver(2);
    let stored = host.files.root.join("anr-fg/full/game/dxgi.dll");
    let game = host.files.read("dxgi.dll");
    host.start(REPAIR, done);
    assert_eq!(fs::read_to_string(&stored).unwrap(), "new");
    assert_eq!(host.version().as_deref(), Some("FG-V.1"));
    assert_eq!(host.files.read("dxgi.dll"), game);
    let shown = host.card();
    assert!(shown.contains("baixados de novo") && shown.contains("Atualizar para FG-V.2"));
}

#[test]
fn a_failure_stays_on_the_card_until_the_next_try() {
    let mut host = Host::new();
    let ended = host.start(DOWNLOAD, done);
    let reason = ended["error"].as_str().unwrap().to_owned();
    let view = host.view();
    let shown = card(&view);
    assert!(shown.contains("Falhou") && shown.contains(&reason));
    assert!(shown.contains("Tentar de novo"));
    // The page of the game offers the same download, and says the same.
    let page = host.page("game");
    assert!(page.contains(&reason) && offers(&page, game_view::DOWNLOAD));

    host.source.publish(&["FG-V.1"]);
    host.source.deliver(2);
    host.start(game_view::DOWNLOAD, done);
    assert!(host.card().contains("Em dia"));
    assert!(offers(&host.page("game"), game_view::INSTALL));
}

#[test]
fn a_download_that_is_stopped_changes_nothing() {
    let mut host = Host::hub();
    host.source.publish(&["FG-V.2"]);
    host.files.anr();
    let before = host.card();
    // One of the two files arrived whole, and the other in part.
    host.source.deliver(1);
    let cancel = |status: &Value| status["progress"]["downloaded"].as_u64() > Some(0);
    for button in [DOWNLOAD, REPAIR] {
        let status = host.start(button, cancel);
        assert_eq!(status["cancel"], "management.anr.cancel");
        host.act("management.anr.cancel", None).unwrap();
        let id = status["id"].as_u64().unwrap();
        let ended = host.until(|host| Some(host.job(id)).filter(done));
        assert!(ended["error"].is_null() && ended["cancel"].is_null());
        assert_eq!(host.version().as_deref(), Some("FG-V.1"));
        let shown = host.card();
        assert!(shown.contains("Cancelado. Nada foi alterado."));
        assert!(
            shown.contains("Atualizar para FG-V.2") && before.contains("Atualizar para FG-V.2")
        );
    }
    let mut stored: Vec<_> = fs::read_dir(&host.files.root)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .filter(|name| name != "game")
        .collect();
    stored.sort();
    assert_eq!(stored, ["anr-fg", "latest-versions.json"]);

    // Without a job there is nothing to stop, and the next download works.
    host.act("management.anr.cancel", None).unwrap();
    host.source.deliver(2);
    host.start(DOWNLOAD, done);
    assert!(host.card().contains("Pronto"));
    assert_eq!(host.version().as_deref(), Some("FG-V.2"));
}

#[test]
fn the_page_of_a_game_says_that_its_download_was_stopped() {
    let mut host = Host::new();
    host.source.publish(&["FG-V.2"]);
    let status = host.start(game_view::DOWNLOAD, |status| status["cancel"].is_string());
    host.act(status["cancel"].as_str().unwrap(), None).unwrap();
    let id = status["id"].as_u64().unwrap();
    host.until(|host| Some(host.job(id)).filter(done));
    let page = host.page("game");
    assert!(page.contains("Cancelado.") && offers(&page, game_view::DOWNLOAD));
}

#[test]
fn a_check_can_be_stopped() {
    let mut host = Host::installed();
    host.source.wait();
    let status = host.start(CHECK, |status| status["cancel"].is_string());
    host.act(status["cancel"].as_str().unwrap(), None).unwrap();
    let id = status["id"].as_u64().unwrap();
    let ended = host.until(|host| Some(host.job(id)).filter(done));
    assert!(ended["error"].is_null());
    assert!(host.card().contains("verificação cancelada"));
}
