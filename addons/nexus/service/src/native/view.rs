//! Builds what the host draws for the Hub and game pages.
use super::*;
use peligames_addon_kit::native_ui::{Category, Control, Subpage as UiSubpage};

/// The last complete page: typing in the search only draws the mod list again.
#[derive(Clone)]
pub(crate) struct CachedPage {
    game: api::GameView,
    warning: Option<Control>,
    categories: Vec<Category>,
    refresh_ms: Option<u64>,
}

/// What is on screen, to show again while a large mod occupies the library.
pub(crate) struct LastView {
    place: Place,
    game: Option<api::GameView>,
    view: View,
}

type Place = (Option<std::path::PathBuf>, Option<String>);

fn place(context: &ui::Context) -> Place {
    (context.directory.clone(), context.game_id.clone())
}

/// What the pages of a game show besides the game itself.
#[derive(Default)]
struct GameData {
    order: order_tab::Order,
    profiles: Option<Value>,
    checks: Option<Value>,
    overrides: Vec<(String, String, Vec<String>)>,
    methods: Vec<advanced_tab::MethodOption>,
    launch: Option<Value>,
    backups: Value,
}

impl GameData {
    fn read(rt: &tokio::runtime::Runtime, game: &api::GameView) -> Self {
        let game_id = &game.id;
        Self {
            order: order_tab::Order::read(rt, game),
            profiles: rt.block_on(api::user_profiles(game_id)).ok(),
            checks: rt.block_on(api::game_checks(game_id)).ok(),
            overrides: rt.block_on(api::mod_overrides(game_id)).unwrap_or_default(),
            methods: rt.block_on(api::deploy_options(game_id)).unwrap_or_default(),
            launch: rt.block_on(api::get_launch_options(game_id)).ok(),
            backups: rt.block_on(api::backup_status(Some(game_id))).unwrap_or_default(),
        }
    }
}

fn finish(view: View) -> Result<Value, RpcError> {
    ui::validate(&view).map_err(|e| rpc_err(&e))?;
    serde_json::to_value(view).map_err(|e| rpc_err(&e.to_string()))
}

fn page(categories: Vec<Category>, refresh_ms: Option<u64>) -> View {
    View {
        title: "Nexus Mods".into(),
        categories,
        select_category: None,
        subpage: None,
        notice: None,
        refresh_ms,
    }
}

impl Service {
    pub(super) fn build_view(&mut self, req: ui::Request) -> Result<Value, RpcError> {
        let t = UiText::from_lang(&req.context.language);
        if let Some(view) = self.filtered_view(&t) {
            return finish(view);
        }
        if let Some(view) = self.refreshed_log_view(&t, &req.context) {
            return finish(view);
        }
        let account = self.rt.block_on(api::account_state()).map_err(|e| rpc_err(&e))?;
        let mut view = if req.context.directory.is_none() && req.context.game_id.is_none() {
            self.hub_view(&t, &account)
        } else {
            self.game_view(&t, &req.context, &account)?
        };
        if let Some(error) = self.state.error.take().or_else(tauri_shim::last_error) {
            tauri_shim::clear_last_error();
            view.notice = Some(format!("{} {error}", t.pick("Aviso:", "Notice:")));
        } else if let Some(note) = self.state.note.take() {
            view.notice = Some(note);
        }
        let game = self.state.shown_game.take();
        // What appears once is not repeated.
        let kept = View { notice: None, select_category: None, ..view.clone() };
        self.state.last_view = Some(LastView { place: place(&req.context), game, view: kept });
        finish(view)
    }

    /// The page as it was, with the download list of now: nothing here waits for the library.
    pub(super) fn busy_view(&self, context: &ui::Context) -> Result<Value, RpcError> {
        let t = UiText::from_lang(&context.language);
        let Some(last) = self.state.last_view.as_ref().filter(|last| last.place == place(context)) else {
            let wait = Control::Callout {
                icon: "download".into(),
                title: t.pick("Preparando um mod", "Preparing a mod").into(),
                subtitle: t.pick("Esta página abre assim que ele terminar.", "This page opens as soon as it finishes.").into(),
                items: Vec::new(),
                actions: Vec::new(),
            };
            let category = controls::category("mods", "Mods", "download", "", vec![controls::section("", vec![wait])]);
            return finish(page(vec![category], Some(900)));
        };
        let mut view = View { refresh_ms: Some(900), ..last.view.clone() };
        let shown = view.categories.iter_mut().find(|category| category.id == "downloads");
        if let (Some(shown), Some(game)) = (shown, &last.game) {
            *shown = downloads_tab::category(&t, game, &api::list_downloads().unwrap_or_default());
        }
        finish(view)
    }

    /// The cached page with the mod list for the text being typed.
    fn filtered_view(&mut self, t: &UiText) -> Option<View> {
        if !std::mem::take(&mut self.state.filter_fast_refresh)
            || tauri_shim::collection_requested()
            || self.state.subpage.is_some()
            || self.state.pending_select_category.is_some()
        {
            return None;
        }
        let CachedPage { game, warning, mut categories, refresh_ms } = self
            .state
            .cached_page
            .clone()
            .filter(|cached| self.state.active_game_id.as_deref() == Some(cached.game.id.as_str()))?;
        let mods = categories.iter_mut().find(|category| category.id == mods_tab::ID)?;
        *mods = mods_tab::category(t, &self.state, &game, warning);
        Some(page(categories, refresh_ms))
    }

    fn hub_view(&mut self, t: &UiText, account: &api::AccountState) -> View {
        self.state.cached_page = None;
        let settings = self.rt.block_on(api::backup_settings()).unwrap_or_default();
        let backups = self.rt.block_on(api::backup_status(None)).unwrap_or_default();
        let categories = hub::categories(t, account, &settings, &backups);
        View {
            select_category: self.state.pending_select_category.take(),
            ..page(categories, collect_downloads_and_refresh(account).1)
        }
    }

    fn game_view(
        &mut self,
        t: &UiText,
        context: &ui::Context,
        account: &api::AccountState,
    ) -> Result<View, RpcError> {
        let support = self.rt.block_on(api::inspect_context_support(context)).map_err(|e| rpc_err(&e))?;
        if let Some(support) = support.filter(|support| !support.supported && !support.has_existing_mods) {
            self.state.active_game_id = None;
            return Ok(self.without_mods(account, unsupported::game(t, account, context, &support)));
        }
        let game_id = self.rt.block_on(api::ensure_game(context)).map_err(|e| rpc_err(&e))?;
        let Some(game) = game_id.and_then(|id| self.current_game(&id)) else {
            return Ok(self.without_mods(account, unsupported::without_folder(t, account)));
        };
        Ok(self.mods_view(t, context, account, &game))
    }

    /// A game the add-on cannot manage keeps nothing of the previous one on screen.
    fn without_mods(&mut self, account: &api::AccountState, categories: Vec<Category>) -> View {
        self.state.pending_select_category = None;
        self.state.subpage = None;
        self.state.cached_page = None;
        page(categories, collect_downloads_and_refresh(account).1)
    }

    fn current_game(&mut self, game_id: &str) -> Option<api::GameView> {
        let read = |service: &Self| service.rt.block_on(api::get_game(game_id)).ok().flatten();
        let game = read(self)?;
        if self.refresh_labels(&game) { read(self) } else { Some(game) }
    }

    fn mods_view(
        &mut self,
        t: &UiText,
        context: &ui::Context,
        account: &api::AccountState,
        game: &api::GameView,
    ) -> View {
        self.sync_active_game(&game.id);
        self.state.shown_game = Some(game.clone());
        if let Some(reference) = tauri_shim::take_collection_request() {
            self.state.collection.reference = reference;
            self.state.subpage = Some(Subpage::Collection);
        }
        api::claim_waiting_downloads(&game.id, &catalog::browse::effective_domain(game));
        let (downloads, refresh_ms) = collect_downloads_and_refresh(account);
        let mut refresh_ms = refresh_ms.or(self.state.labels.working().then_some(900));

        let select_category = self
            .state
            .pending_select_category
            .take()
            .or_else(|| tauri_shim::take_category_redirect(&game.id));
        if select_category.as_deref() == Some("downloads")
            && self.state.subpage.as_ref().is_some_and(|subpage| subpage.is_online() || matches!(subpage, Subpage::Collection))
        {
            self.state.subpage = None;
        }

        let open = match &self.state.install_sequence {
            Some(sequence) => sequence.background.clone(),
            None => self.state.subpage.clone(),
        };
        // An online page covers the whole window: nothing behind it is read.
        let covered = open.as_ref().is_some_and(Subpage::is_online);
        let data = if covered { GameData::default() } else { GameData::read(&self.rt, game) };
        let warning = dialogs::game_checks::warning(t, game, data.checks.as_ref());
        let mut categories = vec![
            mods_tab::category(t, &self.state, game, warning.clone()),
            downloads_tab::category(t, game, &downloads),
        ];
        categories.extend(order_tab::category(t, &self.state, game, &data.order));
        categories.extend([
            profiles_tab::category(t, game, data.profiles.as_ref()),
            advanced_tab::category(t, &self.state, game, &data.methods, data.launch.as_ref(), data.checks.as_ref()),
            usage_tab::category(t),
            game_management::category(t, account, game, &data.backups),
        ]);

        if let Some(Subpage::Logs { tab, .. }) = &open {
            let interval = tab.refresh_ms();
            self.cache_log_view(context, game, &categories, refresh_ms);
            refresh_ms = refresh_ms.or(Some(interval));
        }
        let mut subpage = open.map(|open| self.subpage(t, account, game, open, &data));
        if let Some(dialog) = install_sequence::dialog_section(t, self, game) {
            if let Some(page) = &mut subpage {
                for section in &mut page.sections {
                    section.controls.retain(|control| !matches!(control, Control::Dialog { .. }));
                }
                page.sections.push(dialog);
            } else {
                for category in &mut categories {
                    if matches!(category.id.as_str(), mods_tab::ID | "downloads") {
                        category.sections.push(dialog.clone());
                    }
                }
            }
        }
        self.state.cached_page = (subpage.is_none() && self.state.install_sequence.is_none()).then(|| CachedPage {
            game: game.clone(),
            warning,
            categories: categories.clone(),
            refresh_ms,
        });
        View { select_category, subpage, ..page(categories, refresh_ms) }
    }

    fn subpage(
        &mut self,
        t: &UiText,
        account: &api::AccountState,
        game: &api::GameView,
        open: Subpage,
        data: &GameData,
    ) -> UiSubpage {
        match open {
            Subpage::Catalog => catalog::browse::subpage(t, &mut self.state, &self.rt, game, account),
            Subpage::AssociateGame { filter, games } => catalog::browse::associate_subpage(t, game, &filter, &games),
            Subpage::ModDetail(draft) => catalog::detail::subpage(t, game, &draft),
            Subpage::DownloadQueue(draft) => catalog::queue_dialog::subpage(t, game, &draft),
            Subpage::ModInspector { mod_id } => {
                mod_dialogs::inspector_subpage(t, game, &mod_id, &data.overrides, data.checks.as_ref())
            }
            Subpage::Fomod(draft) => mod_dialogs::fomod_subpage(t, &self.rt, game, &draft),
            Subpage::ManualRoot { mod_id, source } => {
                mod_dialogs::manual_root_subpage(t, &self.rt, game, &mod_id, &source)
            }
            Subpage::Profiles { editing_id, editing_name, removing_id } => dialogs::profiles::subpage(
                t,
                &self.state,
                game,
                data.profiles.as_ref(),
                editing_id.as_deref(),
                &editing_name,
                removing_id.as_deref(),
            ),
            Subpage::Logs { tab, limit_lines } => {
                let content = dialogs::logs::load_content(&self.rt, &game.id, &tab, t);
                dialogs::logs::subpage(t, game, &tab, limit_lines, &content)
            }
            Subpage::Collection => dialogs::collection::subpage(t, &self.state, game, account),
            Subpage::Saves(draft) => {
                let saves = self.rt.block_on(api::saves(&game.id)).unwrap_or_else(|_| json!({ "saves": [] }));
                dialogs::saves::subpage(t, game, &saves, &draft)
            }
            Subpage::DownloadRequirements { title, domain, mod_id, requirements } => {
                downloads_tab::requirements_subpage(t, game, &title, &domain, mod_id, &requirements)
            }
        }
    }
}

fn collect_downloads_and_refresh(
    account: &api::AccountState,
) -> (Vec<crate::commands::nexus_downloads::Download>, Option<u64>) {
    let downloads = api::list_downloads().unwrap_or_default();
    let changing = account.pending
        || api::is_watch_running()
        || downloads.iter().any(|download| crate::commands::nexus_downloads::is_active(&download.status));
    (downloads, changing.then_some(900))
}
