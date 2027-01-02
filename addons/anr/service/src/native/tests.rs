use super::*;
use crate::fixture::{Fixture, Source};
use peligames_addon_kit::native_ui::Control;
use std::{collections::BTreeSet, fs, sync::Arc};

mod downloads;

/// One game open in the launcher, in both languages.
struct Host {
    files: Fixture,
    service: Service,
    context: Context,
    source: Arc<Source>,
}

impl Host {
    fn new() -> Self {
        let files = Fixture::new();
        let source = Arc::new(Source::new());
        Self {
            context: Context {
                language: "pt-BR".into(),
                directory: Some(files.game.clone()),
                game_id: Some("game".into()),
                ..Default::default()
            },
            service: Service::with_origin(source.clone()).unwrap(),
            files,
            source,
        }
    }

    fn installed() -> Self {
        let mut host = Self::new();
        host.files.anr();
        host.act(game_view::INSTALL, None).unwrap();
        host
    }

    fn call(&mut self, method: &str, request: Value) -> Result<Value, RpcError> {
        let host = json!({"component_directory": self.files.root});
        self.service
            .handle(method, json!({"host": host, "request": request}))
    }

    /// Every view is valid and has the same shape in both languages.
    fn view(&mut self) -> View {
        let mut read = |language: &str| {
            let mut context = self.context.clone();
            context.language = language.into();
            let request = json!({"context": context, "action": null});
            let view = self.call("native.view", request).unwrap();
            let view: View = serde_json::from_value(view).unwrap();
            ui::validate(&view).unwrap();
            view
        };
        // A job that ends between two reads changes the page: compare only what stood still.
        loop {
            let (shown, english, again) = (read("pt-BR"), read("en"), read("pt-BR"));
            if ids(&shown) == ids(&again) {
                assert_eq!(ids(&shown), ids(&english));
                return shown;
            }
        }
    }

    fn act(&mut self, id: &str, value: Option<&str>) -> Result<Value, String> {
        let request = json!({"context": self.context, "action": {"id": id, "value": value}});
        self.call("native.action", request).map_err(|e| e.message)
    }

    fn page(&mut self, id: &str) -> String {
        let view = self.view();
        let page = view.categories.iter().find(|page| page.id == id).unwrap();
        serde_json::to_string(page).unwrap()
    }

    fn game(&self) -> Game {
        Game::read(&self.files.game)
    }
}

fn ids(view: &View) -> BTreeSet<String> {
    fn collect(value: &Value, found: &mut BTreeSet<String>) {
        match value {
            Value::Object(map) => {
                found.extend(map.get("id").and_then(Value::as_str).map(Into::into));
                map.values().for_each(|value| collect(value, found));
            }
            Value::Array(list) => list.iter().for_each(|value| collect(value, found)),
            _ => {}
        }
    }
    let mut found = BTreeSet::new();
    collect(&serde_json::to_value(view).unwrap(), &mut found);
    found
}

fn offers(page: &str, id: &str) -> bool {
    page.contains(&format!("\"id\":\"{id}\""))
}

fn open_pages(view: &View) -> Vec<&str> {
    let open = view.categories.iter().filter(|page| page.enabled);
    open.map(|page| page.id.as_str()).collect()
}

#[test]
fn both_languages_have_the_same_texts_and_placeholders() {
    let read = |text| serde_json::from_str::<std::collections::BTreeMap<String, String>>(text);
    let portuguese = read(include_str!("../../../ui/locales/pt-BR.json")).unwrap();
    let english = read(include_str!("../../../ui/locales/en.json")).unwrap();
    assert!(portuguese.keys().eq(english.keys()));
    let names = |text: &str| {
        text.split('{')
            .skip(1)
            .filter_map(|rest| Some(rest.split_once('}')?.0.to_owned()))
            .collect::<BTreeSet<_>>()
    };
    for (key, text) in &portuguese {
        assert!(!text.is_empty() && !english[key].is_empty(), "{key}");
        assert_eq!(names(text), names(&english[key]), "{key}");
    }
}

#[test]
fn a_game_goes_from_the_download_to_the_switch() {
    let mut host = Host::new();
    let view = host.view();
    let pages: Vec<_> = view.categories.iter().map(|page| &page.id).collect();
    assert_eq!(
        pages,
        ["game", "settings", "record", "usage", "reset", "management"]
    );
    assert_eq!(
        open_pages(&view),
        ["game", "record", "usage", "reset", "management"]
    );
    let page = host.page("game");
    assert!(offers(&page, game_view::DOWNLOAD) && !offers(&page, game_view::INSTALL));
    assert_eq!(
        host.act(game_view::INSTALL, None).unwrap_err(),
        "Baixe o ANR em Gerenciar."
    );
    assert!(!host.files.has("OptiScaler"));

    host.files.anr();
    let page = host.page("game");
    assert!(offers(&page, game_view::INSTALL) && !offers(&page, game_view::DOWNLOAD));
    let answer = host.act(game_view::INSTALL, None).unwrap();
    assert_eq!(
        answer["launch"]["line"],
        "WINEDLLOVERRIDES=\"dxgi=n,b\" %command%"
    );
    let view = host.view();
    assert_eq!(open_pages(&view).len(), 6);
    assert!(view.notice.unwrap().starts_with("Instalado."));
    assert_eq!(host.view().notice, None);
    let page = host.page("game");
    assert!(offers(&page, game_view::ENABLED) && page.contains("\"checked\":true"));

    host.act(game_view::ENABLED, Some("off")).unwrap();
    assert!(!host.game().generating());
    assert!(host.page("game").contains("Desligado"));
    host.act(game_view::ENABLED, Some("on")).unwrap();
    assert!(host.game().generating());

    let answer = host.act(game_view::REMOVE, None).unwrap();
    assert!(answer["launch"]["line"].is_null());
    assert_eq!(host.game().installation, None);
    assert!(!host.files.has("dxgi.dll") && !host.files.has("OptiScaler.ini"));
}

#[test]
fn installation_options_choose_the_loader_and_show_the_folder() {
    let mut host = Host::new();
    host.files.anr();
    let has_path = |view: &View| {
        let controls = view.categories[0].sections.iter().flat_map(|s| &s.controls);
        controls
            .into_iter()
            .any(|c| matches!(c, Control::Path { .. }))
    };
    let closed = host.view();
    assert!(!has_path(&closed) && !ids(&closed).contains(game_view::LOADER));
    host.act("card.install", None).unwrap();
    let open = host.view();
    assert!(has_path(&open) && ids(&open).contains(game_view::LOADER));
    assert!(!ids(&open).contains(game_view::MODE));

    assert!(host.act(game_view::LOADER, Some("d3d12.dll")).is_err());
    host.act(game_view::LOADER, Some("winmm.dll")).unwrap();
    let answer = host.act(game_view::INSTALL, None).unwrap();
    assert_eq!(
        answer["launch"]["line"],
        "WINEDLLOVERRIDES=\"winmm=n,b\" %command%"
    );
    assert!(host.files.has("winmm.dll") && !host.files.has("dxgi.dll"));
    let answer = host.act(game_view::UPDATE, None).unwrap();
    assert_eq!(
        answer["launch"]["line"],
        "WINEDLLOVERRIDES=\"winmm=n,b\" %command%"
    );
}

#[test]
fn a_game_with_optiscaler_receives_only_anr_unless_the_person_chooses() {
    let mut host = Host::new();
    host.files.anr();
    host.files.write("OptiScaler.ini", "[Menu]\nScale=1.5\n");
    let page = host.page("settings");
    assert!(offers(&page, "setting.menu_scale") && !offers(&page, "setting.max_generated"));

    host.act("card.install", None).unwrap();
    host.act(game_view::MODE, Some(game_view::FULL)).unwrap();
    let page = host.page("game");
    assert!(page.contains("a pasta OptiScaler inteira é apagada"));
    host.act(game_view::MODE, Some("addon")).unwrap();
    assert!(!offers(&host.page("game"), game_view::LOADER));

    assert!(host.act(game_view::INSTALL, None).unwrap().is_null());
    assert_eq!(
        host.game().installation,
        Some(crate::game::Installation::Addon)
    );
    host.act(game_view::REMOVE, None).unwrap();
    assert_eq!(
        host.files.read("OptiScaler.ini"),
        "[Menu]\nScale=1.5\n[FrameGen]\n[FSR]\n[DRS]\n"
    );
}

#[test]
fn blocked_games_say_why_and_refuse_changes() {
    let mut host = Host::installed();
    host.context.running = true;
    let page = host.page("game");
    assert!(page.contains("O jogo está aberto"));
    for (id, value) in [
        (game_view::ENABLED, Some("off")),
        (game_view::REMOVE, None),
        ("setting.max_generated", Some("2")),
        (reset::RESTORE, None),
    ] {
        assert_eq!(
            host.act(id, value).unwrap_err(),
            "Feche o jogo para mudar o ANR."
        );
    }
    assert!(host.game().generating());

    host.context.running = false;
    host.context.native_game = true;
    assert_eq!(open_pages(&host.view()), ["game", "management"]);
    assert!(
        host.page("game")
            .contains("Só funciona em jogos de Windows")
    );
    assert!(host.act(game_view::REMOVE, None).is_err());

    host.context.native_game = false;
    host.context.directory = Some("/peligames-missing-folder".into());
    assert_eq!(open_pages(&host.view()), ["game", "management"]);
    assert!(host.page("game").contains("Não encontrei a pasta do jogo"));
}

#[test]
fn one_card_solves_what_keeps_anr_from_working() {
    let mut host = Host::installed();
    host.act("setting.menu", Some("false")).unwrap();
    host.act("setting.provider", Some("Nukems")).unwrap();
    let page = host.page("game");
    assert!(offers(&page, game_view::MENU_ON) && !offers(&page, game_view::USE_ANR));
    host.act(game_view::MENU_ON, None).unwrap();
    let page = host.page("game");
    assert!(offers(&page, game_view::USE_ANR) && page.contains("Em uso: Nukems."));
    host.act(game_view::USE_ANR, None).unwrap();
    assert!(!offers(&host.page("game"), game_view::USE_ANR));
    assert_eq!(host.game().provider(), ANR);
}

#[test]
fn options_show_what_is_in_use_and_accept_only_their_values() {
    let mut host = Host::installed();
    let page = host.page("settings");
    assert!(offers(&page, "setting.max_generated") && !offers(&page, "setting.path"));
    host.act("card.advanced", None).unwrap();
    host.act("card.optiscaler", None).unwrap();
    let page = host.page("settings");
    assert!(offers(&page, "setting.path") && offers(&page, "setting.menu"));
    // The official file says `auto` for a menu that is on.
    let menu = page.split("\"id\":\"setting.menu\"").nth(1).unwrap();
    assert!(
        menu.split("\"on\"")
            .next()
            .unwrap()
            .contains("\"checked\":true")
    );
    assert!(!page.contains("Gravador nr-record"));

    host.act("setting.max_generated", Some("3")).unwrap();
    host.act("setting.menu_key", Some("0x70")).unwrap();
    assert!(host.view().notice.unwrap().starts_with("Salvo."));
    for (id, value) in [
        ("setting.max_generated", "9"),
        ("setting.menu_key", "F1"),
        ("setting.unknown", "1"),
    ] {
        assert!(host.act(id, Some(value)).is_err(), "{id}");
    }
    let game = host.game();
    let key = game::Setting::OptiScaler("Menu", "ShortcutKey");
    assert_eq!(game.value(key), Some("0x70"));
    assert_eq!(game.value(game::Setting::Anr("max_generated")), Some("3"));

    host.act(reset::RESTORE, None).unwrap();
    let game = host.game();
    assert_eq!(game.value(game::Setting::Anr("max_generated")), Some("5"));
    assert_eq!(game.value(key), Some("0x70"));
}

#[test]
fn values_written_by_other_programs_stay_visible() {
    let mut host = Host::installed();
    host.act("card.optiscaler", None).unwrap();
    let ini = host.files.read("OptiScaler.ini");
    let ini = ini.replace("Dx12Upscaler=dlss", "Dx12Upscaler=fsr22");
    host.files.write(
        "OptiScaler.ini",
        &ini.replace("Scale=auto", "Scale=1.500000"),
    );
    let page = host.page("settings");
    assert!(page.contains("\"value\":\"fsr22\"") && page.contains("\"value\":\"1.5\",\"choices\""));
    host.files.write(
        "OptiScaler/custom/Apex Neural Rendering/dlssg/nr_fg.ini",
        "max_generated = 7\n",
    );
    assert!(host.page("settings").contains("\"value\":\"7\""));
}

#[test]
fn the_recorder_has_its_own_page() {
    let mut host = Host::new();
    assert!(offers(&host.page("record"), record::OPEN_GAME));
    host.act(record::OPEN_GAME, None).unwrap();
    assert_eq!(host.view().select_category.as_deref(), Some("game"));

    host.files.anr();
    host.act(game_view::INSTALL, None).unwrap();
    assert!(offers(&host.page("record"), record::DOWNLOAD));
    host.files.recorder();
    assert!(offers(&host.page("record"), record::INSTALL));
    host.act(record::INSTALL, None).unwrap();
    let page = host.page("record");
    assert!(page.contains("F6 grava e para, F9 faz"));
    assert!(host.page("game").contains("O gravador está ligado"));
    host.act("card.capture", None).unwrap();
    assert!(offers(&host.page("record"), "setting.forward"));

    host.act("setting.record_key", Some("F8")).unwrap();
    let shared = "OptiScaler/custom/nr-record/dlss/nr_record.ini";
    assert_eq!(host.files.read(shared), "record_key = F8\n");
    host.act("setting.provider", Some(ANR)).unwrap();
    assert!(offers(&host.page("record"), record::ENABLE));
    host.act(record::ENABLE, None).unwrap();
    assert_eq!(host.game().provider(), RECORDER);
    host.act(record::REMOVE, None).unwrap();
    assert_eq!(host.game().provider(), ANR);
    assert!(!host.game().has_recorder());
}

#[test]
fn the_hub_has_only_what_is_downloaded() {
    let mut host = Host::new();
    host.context.game_id = None;
    host.context.directory = None;
    let view = host.view();
    assert_eq!(open_pages(&view), ["management"]);
    assert!(ids(&view).contains("management.anr.download.primary"));
    host.files.anr();
    host.files.recorder();
    let page = host.page("management");
    assert!(page.contains("Para instalar ou atualizar em um jogo") && page.contains("FG-V.1"));
    assert!(offers(&page, management::VIEWER) && offers(&page, "management.recorder.remove"));
    assert!(
        host.act(management::VIEWER, None)
            .unwrap_err()
            .starts_with("O comparador não veio")
    );
    host.act("management.anr.remove", None).unwrap();
    host.act("management.recorder.remove", None).unwrap();
    assert!(!host.files.root.join("anr-fg").exists());
    assert!(!host.files.root.join("nr-record").exists());
}

#[test]
fn removing_the_download_keeps_the_games() {
    let mut host = Host::installed();
    host.act("management.anr.remove", None).unwrap();
    host.act("card.files", None).unwrap();
    let page = host.page("game");
    assert!(offers(&page, game_view::ENABLED) && page.contains("Baixe o ANR em Gerenciar."));
    assert!(host.act(game_view::UPDATE, None).is_err());
    host.act(game_view::REMOVE, None).unwrap();
}

#[test]
fn known_failures_say_what_to_do() {
    let t = Text::new("pt-BR");
    let told = |detail: &str| explain(t, &Failure::Files(detail.into()));
    assert!(told("write (os error 28)").starts_with("Falta espaço"));
    assert!(told("open (os error 13)").starts_with("Sem permissão"));
    assert!(told("(os error 17)").contains("(os error 17)"));
    let lock = "Configuration is being changed by another process; try again";
    assert!(told(lock).starts_with("Outro programa"));

    let mut host = Host::installed();
    let profile = "OptiScaler/custom/Apex Neural Rendering/dlssg/nr_fg.ini";
    fs::remove_file(host.files.game.join(profile)).unwrap();
    let error = host.act(reset::RESTORE, None).unwrap_err();
    assert!(error.starts_with("Não foi possível mudar os arquivos."));
}

#[test]
fn a_second_operation_waits_for_the_first() {
    let mut host = Host::installed();
    let (send, receive) = tokio::sync::oneshot::channel::<()>();
    host.service
        .jobs
        .start(&host.service.runtime, move |_| async move {
            let _ = receive.await;
            Ok(Value::Null)
        })
        .unwrap();
    for id in [
        game_view::DOWNLOAD,
        game_view::UPDATE,
        "management.anr.remove",
    ] {
        assert_eq!(
            host.act(id, None).unwrap_err(),
            "Espere terminar o download em andamento."
        );
    }
    send.send(()).unwrap();
}

#[test]
fn the_overview_tells_whether_anr_is_on_and_is_empty_without_it() {
    let mut host = Host::new();
    host.context.overview = true;
    assert!(host.view().categories.is_empty());

    let mut host = Host::installed();
    host.context.overview = true;
    for (value, text) in [(ON, "Ligado"), ("false", "Desligado")] {
        host.act(game_view::ENABLED, Some(value)).unwrap();
        assert_eq!(open_pages(&host.view()).len(), usize::from(value == ON));
        assert!(host.page("overview").contains(text));
    }
    // From there the launcher turns it off.
    host.act(game_view::ENABLED, Some(ON)).unwrap();
    assert!(offers(&host.page("overview"), game_view::ENABLED));
    host.act(game_view::ENABLED, Some("off")).unwrap();
    assert!(open_pages(&host.view()).is_empty());
}
