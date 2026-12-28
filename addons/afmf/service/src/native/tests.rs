use super::*;
mod downloads;
#[path = "../../../tests/fixtures.rs"]
mod fixtures;
use fixtures::Fixture;
use peligames_addon_kit::{
    managed::Shelf,
    native_ui::{Executable, Launch, Selection},
};
use peligames_afmf::releases;
use serde_json::json;
use std::fs;

/// One game open in a launcher that saves what the service asks for.
struct Desk {
    files: Fixture,
    shelf: Arc<Shelf>,
    service: Service,
    context: Context,
}

impl Desk {
    fn new() -> Self {
        let launch = Launch {
            supported: true,
            executable: Executable {
                bits: Some(64),
                windows: true,
            },
            ..Default::default()
        };
        let shelf = Arc::new(Shelf::default());
        Self {
            files: Fixture::new(),
            service: Service::with_origin(shelf.clone()).unwrap(),
            shelf,
            context: Context {
                language: "pt-BR".into(),
                game_id: Some("game".into()),
                launch: Some(launch),
                ..Default::default()
            },
        }
    }

    fn call(&self, method: &str, request: Value) -> Result<Value, RpcError> {
        let host = json!({"component_directory": self.files.0});
        self.service
            .handle(method, json!({"host": host, "request": request}))
    }

    fn view(&self) -> View {
        let request = json!({"context": self.context, "action": null});
        let view = serde_json::from_value(self.call("native.view", request).unwrap()).unwrap();
        ui::validate(&view).unwrap();
        view
    }

    /// Runs the action and, when it starts a job, waits for the end of it.
    fn act(&self, id: &str, value: Option<&str>) -> Result<Value, String> {
        let request = json!({"context": self.context, "action": {"id": id, "value": value}});
        let answer = self.call("native.action", request).map_err(|e| e.message)?;
        let Some(job) = answer["job"].as_u64() else {
            return Ok(answer);
        };
        for _ in 0..400 {
            let status = self.call("job.inspect", json!({"id": job})).unwrap();
            if status["done"] == true {
                return match status["error"].as_str() {
                    Some(error) => Err(error.into()),
                    None => Ok(status["result"].clone()),
                };
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        panic!("the job did not finish");
    }

    fn save(&mut self, answer: &Value) {
        let selection: Selection =
            serde_json::from_value(answer["launch"]["selection"].clone()).unwrap();
        self.context.launch.as_mut().unwrap().selection = Some(selection);
    }

    /// A fresh answer of the release catalog, so that nothing here uses the network.
    fn catalog(&self, version: &str) {
        let checked = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs();
        let release = json!({
            "version": version,
            "url": url(version),
            "hash": "0".repeat(64),
        });
        fs::create_dir_all(self.files.0.join("afmf")).unwrap();
        fs::write(
            self.files.0.join("afmf/release.json"),
            json!({"checked": checked, "release": release}).to_string(),
        )
        .unwrap();
    }
}

fn url(version: &str) -> String {
    format!("https://github.com/serialexperimentslainnnn/afmf-linux/releases/download/v{version}/afmf-linux-{version}-x86_64.tar.xz")
}

fn open_pages(view: &View) -> Vec<&str> {
    let open = view.categories.iter().filter(|page| page.enabled);
    open.map(|page| page.id.as_str()).collect()
}

fn management(view: &View) -> String {
    let page = view.categories.last().unwrap();
    assert_eq!(page.id, "management");
    serde_json::to_string(page).unwrap()
}

fn offers(view: &View, id: &str) -> bool {
    management(view).contains(&format!("\"id\":\"{id}\""))
}

#[test]
fn without_the_component_only_its_page_opens_until_the_game_uses_it() {
    let mut desk = Desk::new();
    let view = desk.view();
    let pages: Vec<_> = view
        .categories
        .iter()
        .map(|page| page.id.as_str())
        .collect();
    assert_eq!(pages, ["game", "settings", "usage", "management"]);
    assert_eq!(open_pages(&view), ["management"]);
    assert!(offers(&view, "runtime.download.primary"));
    let refusal = desk.act("game.enabled", Some("on")).unwrap_err();
    assert_eq!(refusal, "Baixe o AFMF em Gerenciar.");

    desk.context.launch.as_mut().unwrap().selection = Some(Selection {
        enabled: true,
        data: json!({}),
    });
    assert_eq!(open_pages(&desk.view()), ["game", "management"]);
    assert!(desk.act("game.manage", None).unwrap().is_null());
    assert_eq!(desk.view().select_category.as_deref(), Some("management"));
    assert_eq!(desk.view().select_category, None);
    let answer = desk.act("game.enabled", Some("off")).unwrap();
    assert_eq!(answer["launch"]["selection"]["enabled"], false);
}

#[test]
fn the_component_page_alone_opens_in_the_hub() {
    let mut desk = Desk::new();
    desk.files.runtime("1.3.1");
    desk.context = Context {
        language: "en".into(),
        ..Default::default()
    };
    let view = desk.view();
    assert_eq!(open_pages(&view), ["management"]);
    assert!(management(&view).contains("open a game"));
    desk.context.game_id = Some("game".into());
    assert!(!management(&desk.view()).contains("open a game"));
}

#[test]
fn preparing_the_component_leads_to_the_game_once() {
    let desk = Desk::new();
    // Stored, but not in use: preparing it needs no download.
    desk.files.runtime("1.4.0");
    desk.catalog("1.4.0");
    let view = desk.view();
    assert_eq!(open_pages(&view), ["management"]);
    assert!(offers(&view, "runtime.select.1.4.0"));
    desk.act("runtime.download.primary", None).unwrap();
    let view = desk.view();
    assert_eq!(view.select_category.as_deref(), Some("game"));
    assert_eq!(open_pages(&view).len(), 4);
    assert!(management(&view).contains("Em dia"));
    assert_eq!(desk.view().select_category, None);

    // Repeating it from an old page changes nothing.
    let repeated = desk.act("runtime.download.primary", None).unwrap();
    assert!(repeated.is_null());
    assert_eq!(desk.view().select_category, None);
}

#[test]
fn an_update_is_offered_only_when_it_can_be_used() {
    let desk = Desk::new();
    desk.files.runtime("1.3.1");
    let update = "runtime.download.primary";
    let view = desk.view();
    assert!(management(&view).contains("ainda não verificada") && !offers(&view, update));
    desk.catalog("1.4.0");
    let view = desk.view();
    assert!(management(&view).contains("Atualizar para 1.4.0") && offers(&view, update));
    desk.catalog("2.0.0");
    let view = desk.view();
    assert!(management(&view).contains("A versão 2.0.0 ainda não") && !offers(&view, update));

    // Already stored: it is put in use without downloading it again.
    desk.files.runtime("1.4.0");
    desk.catalog("1.4.0");
    assert!(offers(&desk.view(), "runtime.select.1.4.0"));
    desk.act(update, None).unwrap();
    assert_eq!(desk.shelf.asked(""), 0);
    let view = desk.view();
    assert!(offers(&view, "runtime.select.1.3.1") && !offers(&view, "runtime.select.1.4.0"));
    assert_eq!(view.select_category, None);
    desk.act("runtime.remove", None).unwrap();
    assert!(management(&desk.view()).contains("Instalada: 1.3.1"));
    desk.act("runtime.remove", None).unwrap();
    assert_eq!(open_pages(&desk.view()), ["management"]);
}

#[test]
fn an_update_never_leaves_the_version_in_use_for_an_older_one() {
    let desk = Desk::new();
    desk.files.runtime("1.3.1");
    desk.files.runtime("1.4.0");
    desk.act("runtime.select.1.4.0", None).unwrap();
    for latest in ["2.0.0", "1.3.1", "1.4.0"] {
        desk.catalog(latest);
        assert!(!offers(&desk.view(), "runtime.download.primary"));
        let repeated = desk.act("runtime.download.primary", None).unwrap();
        assert!(repeated.is_null());
        assert_eq!(component::current(&desk.files.0), "1.4.0");
    }
}

#[test]
fn a_saved_option_is_confirmed_once_and_a_refused_one_is_not() {
    let mut desk = Desk::new();
    desk.files.runtime("1.3.1");
    let answer = desk.act("game.tuning.min_fps", Some("45")).unwrap();
    // The launcher refused it: the game keeps what it had.
    assert_eq!(desk.view().notice, None);
    desk.act("game.tuning.min_fps", Some("45")).unwrap();
    desk.save(&answer);
    let notice = desk.view().notice;
    assert_eq!(
        notice.as_deref(),
        Some("Salvo. Vale na próxima abertura do jogo.")
    );
    assert_eq!(desk.view().notice, None);

    // A number above the limit is confirmed with the one that was kept, even when nothing changes.
    let capped = "Salvo como 240, o máximo. Vale na próxima abertura do jogo.";
    let answer = desk.act("game.tuning.min_fps", Some("999")).unwrap();
    desk.save(&answer);
    assert_eq!(desk.view().notice.as_deref(), Some(capped));
    assert!(desk
        .act("game.tuning.min_fps", Some("999"))
        .unwrap()
        .is_null());
    assert_eq!(desk.view().notice.as_deref(), Some(capped));
    let answer = desk.act("game.tuning.min_fps", Some("45")).unwrap();
    desk.save(&answer);

    let answer = desk.act("game.enabled", Some("on")).unwrap();
    let saved = &answer["launch"]["selection"];
    assert_eq!(
        (&saved["enabled"], &saved["data"]["min_fps"]),
        (&json!(true), &json!(45))
    );
}

#[test]
fn an_open_game_refuses_changes() {
    let mut desk = Desk::new();
    desk.files.runtime("1.3.1");
    desk.context.running = true;
    for id in ["game.enabled", "game.tuning.pacing", "runtime.remove.1.3.1"] {
        let refusal = desk.act(id, Some("on")).unwrap_err();
        assert_eq!(refusal, "Feche o jogo para mudar o AFMF.");
    }
    assert!(desk.files.0.join("afmf/versions/1.3.1").is_dir());
}

#[test]
fn failures_of_the_component_say_what_to_do() {
    use peligames_afmf::download;
    let desk = Desk::new();
    let t = Text::new("pt-BR");
    let known = |key, detail: &str| assert_eq!(errors::text(t, "error_files", detail), t.get(key));
    let builtin = releases::builtin();
    let refused = download::install_bytes(&desk.files.0, &builtin, b"other");
    known("error_package", &refused.unwrap_err());
    let path = desk.files.runtime("1.4.0");
    let contents = |file: &str, bytes: &[u8]| {
        fs::write(path.join(file), bytes).unwrap();
        let refused = peligames_afmf::runtime::validate(&path).unwrap_err();
        known("error_contents", &refused);
    };
    contents("afmf-linux.json", br#"{"layer":{"name":"VK_LAYER_OTHER"}}"#);
    contents("afmf-linux.json", b"{");
    contents("libafmf-linux.so", &[0; 64]);
    contents("libafmf-linux.so", b"");
    desk.files.runtime("2.0.0");
    let refused = desk.act("runtime.select.2.0.0", None).unwrap_err();
    assert_eq!(refused, t.get("error_version"));
    let space = std::io::Error::from_raw_os_error(28).to_string();
    known("error_space", &space);
    let other = errors::text(t, "error_files", "cause");
    assert!(other.ends_with("(cause)") && !other.contains('{'));
    assert_eq!(
        errors::text(t, "error_download", "dns"),
        t.get("error_download")
    );

    known(
        "error_in_use",
        "Close games using this component before removing it",
    );
}

#[test]
fn both_languages_have_every_text_and_none_is_left_over() {
    let (portuguese, english) = (Text::new("pt-BR").0, Text::new("en").0);
    let keys: Vec<_> = portuguese.keys().collect();
    assert_eq!(keys, english.keys().collect::<Vec<_>>());
    let source = [
        include_str!("../native.rs"),
        include_str!("downloads.rs"),
        include_str!("errors.rs"),
        include_str!("management.rs"),
        include_str!("game_view.rs"),
        include_str!("game_view/blockers.rs"),
        include_str!("game_view/options.rs"),
        include_str!("game_view/usage.rs"),
    ]
    .concat();
    for key in keys {
        assert!(source.contains(&format!("\"{key}\"")), "unused text: {key}");
    }
}

#[test]
fn the_package_describes_a_launch_integration_with_native_screens() {
    use peligames_addon_kit::manifest::{Capability, Manifest, Target};
    let manifest: Manifest =
        serde_json::from_str(include_str!("../../../manifest.native.json")).unwrap();
    manifest.validate().unwrap();
    assert_eq!(
        manifest.entrypoints.ui.as_deref(),
        Some("ui/index.native.json")
    );
    assert!(manifest.capabilities.contains(&Capability::NativeLaunch));
    assert!(!manifest.capabilities.contains(&Capability::GameFiles));
    let targets: Vec<_> = manifest
        .contributions
        .iter()
        .map(|own| &own.target)
        .collect();
    assert_eq!(targets, [&Target::Settings, &Target::GameFrameGeneration]);
    let descriptor: ui::Descriptor =
        serde_json::from_str(include_str!("../../../ui/index.native.json")).unwrap();
    assert_eq!(descriptor.schema_version, 1);
}
