//! Native screens of the ANR integration: which pages exist and where each action goes.
mod controls;
mod downloads;
mod fields;
mod game_view;
mod management;
mod messages;
mod options;
mod overview;
mod pages;
mod record;
mod reset;
#[cfg(test)]
mod tests;
mod usage;

pub(crate) use pages::Pages;

use crate::{
    Service, component,
    download::versions,
    encode, error,
    failure::{Failure, Result as Outcome},
    game::{self, ANR, FG_OFF, FG_ON, FG_PROVIDER, Game, OVERLAY_MENU, RECORDER},
    install, recorder,
};
use controls::{ON, category};
use messages::{Text, explain};
use pages::Memory;
use peligames_addon_kit::{
    managed::{Activity, Versions},
    native_ui::{self as ui, Category, Context, View},
    protocol::RpcError,
};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

/// While something is downloaded or checked.
const REFRESH_MS: u64 = 1000;

/// What the pages of one request show.
struct Screen<'a> {
    t: Text,
    root: &'a Path,
    /// Why the game has no pages of its own, when it does not.
    game: Outcome<Game>,
    running: bool,
    memory: Memory,
    activity: Activity,
    /// The newest versions, as the origin last told them.
    versions: Option<Versions>,
}

fn open_game(context: &Context) -> Outcome<Game> {
    if context.native_game {
        return Err(Failure::LinuxGame);
    }
    context
        .directory
        .as_deref()
        .filter(|directory| directory.is_absolute() && directory.is_dir())
        .map(Game::read)
        .ok_or(Failure::UnknownFolder)
}

fn has_game(context: &Context) -> bool {
    context.game_id.is_some() || context.directory.is_some()
}

pub(crate) fn view(
    service: &mut Service,
    root: &Path,
    request: ui::Request,
) -> Result<Value, RpcError> {
    let context = request.context;
    let t = Text::new(&context.language);
    if context.overview {
        let view = overview::view(t, open_game(&context).ok().as_ref());
        ui::validate(&view).map_err(|e| error(e.to_string()))?;
        return encode(&view);
    }
    let (memory, once) = service.pages.show(&context);
    let in_game = has_game(&context);
    if !in_game {
        // Without a game, Manage is the page that is open.
        downloads::check_if_old(service, root);
    }
    // Before the cards: what ends while they are made is shown by the next view.
    let working = service.activity.running();
    let screen = Screen {
        t,
        root,
        game: open_game(&context),
        running: context.running,
        memory,
        activity: service.activity.clone(),
        versions: versions(root),
    };
    let mut categories = if in_game {
        game_pages(&screen)
    } else {
        Vec::new()
    };
    categories.push(category(
        management::ID,
        t.get("tab_manage"),
        "download",
        t.get("tab_manage_hint"),
        management::sections(&screen, in_game),
    ));
    let view = View {
        title: t.get("title").into(),
        categories,
        notice: once.notice.map(|key| t.get(key).into()),
        select_category: once.category.map(Into::into),
        refresh_ms: working.then_some(REFRESH_MS),
        ..Default::default()
    };
    ui::validate(&view).map_err(|e| error(e.to_string()))?;
    encode(&view)
}

fn game_pages(screen: &Screen) -> Vec<Category> {
    let t = screen.t;
    let mut main = category(
        game_view::ID,
        t.get("tab_game"),
        "settings",
        "",
        game_view::sections(screen),
    );
    main.hide_header = true;
    let mut pages = vec![main];
    let game = screen.game.as_ref().ok();
    let mut page = |id, label, icon, hint, sections: Option<_>| {
        let hint = match (&sections, game) {
            (Some(_), _) => hint,
            (None, Some(_)) => "options_locked",
            (None, None) => "game_locked",
        };
        let open = sections.is_some();
        let mut page = category(
            id,
            t.get(label),
            icon,
            t.get(hint),
            sections.unwrap_or_default(),
        );
        page.enabled = open;
        pages.push(page);
    };
    page(
        "settings",
        "tab_options",
        "sliders",
        "tab_options_hint",
        game.filter(|game| game.installation.is_some() || game.has_optiscaler())
            .map(|game| options::sections(screen, game)),
    );
    page(
        "record",
        "tab_record",
        "connection-platform",
        "tab_record_hint",
        game.map(|game| record::sections(screen, game)),
    );
    page(
        "usage",
        "tab_usage",
        "library-info",
        "tab_usage_hint",
        game.map(|game| usage::sections(screen, game)),
    );
    page(
        // The launcher opens this page from the menu of the game.
        "reset",
        "tab_reset",
        "repair",
        "tab_reset_hint",
        game.map(|game| reset::sections(screen, game)),
    );
    pages
}

pub(crate) fn action(
    service: &mut Service,
    root: PathBuf,
    request: ui::Request,
) -> Result<Value, RpcError> {
    let action = request.action.ok_or_else(|| error("Missing ANR action"))?;
    let context = request.context;
    let t = Text::new(&context.language);
    let value = action.value.unwrap_or_default();
    run(service, root, &context, &action.id, &value).map_err(|e| error(explain(t, &e)))
}

fn run(
    service: &mut Service,
    root: PathBuf,
    context: &Context,
    id: &str,
    value: &str,
) -> Outcome<Value> {
    if let Some((package, operation)) = downloads::requested(id) {
        let t = Text::new(&context.language);
        return downloads::start(service, root, t, package, operation);
    }
    match id {
        record::VIEWER | management::VIEWER => {
            component::open_viewer(&root)?;
            service.pages.of(context).tell("viewer_opened");
            return Ok(Value::Null);
        }
        record::OPEN_GAME => {
            service.pages.of(context).open(game_view::ID);
            return Ok(Value::Null);
        }
        _ => {}
    }
    if let Some(card) = id.strip_prefix(controls::CARD) {
        service.pages.of(context).toggle(card);
        return Ok(Value::Null);
    }

    let game = open_game(context)?;
    if context.running {
        return Err(Failure::GameRunning);
    }
    let directory = game.directory.as_path();
    let page = service.pages.of(context);
    match id {
        game_view::MODE => page.full = Some(value == game_view::FULL),
        game_view::LOADER => {
            let loader = install::LOADERS.into_iter().find(|own| *own == value);
            page.loader = Some(loader.ok_or(Failure::Value)?);
        }
        game_view::INSTALL => {
            let target = page.target(&game);
            idle(service)?;
            let line = install::install(&root, directory, &target)?;
            service.pages.of(context).installed();
            return Ok(line.map_or(Value::Null, |line| json!({"launch": {"line": line}})));
        }
        game_view::UPDATE => {
            let target = game.installation.clone().ok_or(Failure::NotInstalled)?;
            idle(service)?;
            let line = install::install(&root, directory, &target)?;
            service.pages.of(context).tell("updated");
            return Ok(line.map_or(Value::Null, |line| json!({"launch": {"line": line}})));
        }
        game_view::REMOVE => {
            install::remove(directory)?;
            page.tell("removed");
            return Ok(json!({"launch": {"line": null}}));
        }
        game_view::ENABLED => {
            game.installation.as_ref().ok_or(Failure::NotInstalled)?;
            let input = if value == ON { FG_ON } else { FG_OFF };
            game::save(directory, game::FG_INPUT, input)?;
            page.tell("saved");
        }
        game_view::USE_ANR => {
            game.installation.as_ref().ok_or(Failure::NotInstalled)?;
            game::save(directory, FG_PROVIDER, ANR)?;
            page.tell("saved");
        }
        game_view::MENU_ON => {
            game::save(directory, OVERLAY_MENU, "true")?;
            page.tell("saved");
        }
        record::INSTALL => {
            recorder::install(&root, directory)?;
            page.tell("record_added");
        }
        record::REMOVE => {
            recorder::remove(directory)?;
            page.tell("record_removed");
        }
        record::ENABLE => {
            if !game.has_recorder() {
                return Err(Failure::MissingRecorder);
            }
            game::save(directory, FG_PROVIDER, RECORDER)?;
            page.tell("saved");
        }
        reset::RESTORE => {
            game::restore_defaults(directory)?;
            page.tell("reset_done");
        }
        _ => {
            let (setting, value) = fields::change(id, value)?;
            game::save(directory, setting, value)?;
            page.tell("saved");
        }
    }
    Ok(Value::Null)
}

/// The packages are not read while a download replaces them.
fn idle(service: &Service) -> Outcome<()> {
    service.jobs.idle().map_err(|_| Failure::Busy)
}
