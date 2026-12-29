//! Sends each action to the module that owns it.
use super::*;

impl Service {
    /// The search of the mod list works on the cached page, without the mod library.
    pub(super) fn only_filters(&self, req: &ui::Request) -> bool {
        self.state.cached_page.is_some()
            && req.action.as_ref().is_some_and(|action| matches!(action.id.as_str(), "mods.filter" | "mods.search.toggle"))
    }

    pub(super) fn run_action(&mut self, req: ui::Request) -> Result<Value, RpcError> {
        let Some(action) = req.action.clone() else {
            return Ok(json!({"ok": true}));
        };
        let id = action.id.as_str();
        if id == "launch.active-valheim-profile" {
            let started = self.rt.block_on(crate::commands::nexus_local::launch_valheim_profile(req.context))
                .map_err(|error| rpc_err(&error))?;
            return Ok(json!({ "started": started }));
        }
        let t = UiText::from_lang(&req.context.language);
        let val = action.value.clone().unwrap_or_default();

        if self.only_filters(&req) {
            if id == "mods.filter" {
                self.state.mod_filter = val;
            } else {
                self.state.mod_search_open = !self.state.mod_search_open;
                if !self.state.mod_search_open {
                    self.state.mod_filter.clear();
                }
            }
            self.state.filter_fast_refresh = true;
            return Ok(json!({"ok": true}));
        }
        self.state.filter_fast_refresh = false;
        self.state.cached_page = None;
        self.state.cached_log_view = None;

        if id == "dialog.close" {
            self.state.subpage = None;
            return Ok(json!({"ok": true}));
        }

        if let Some(res) = connection::handle_action(self, id, &val, &req.context.language, &t)? {
            return Ok(res);
        }
        if let Some(res) = hub::handle_action(self, &req.context, id, &t)? {
            return Ok(res);
        }
        if let Some(res) = backup::handle_action(self, id, &val, &t)? {
            return Ok(res);
        }
        if let Some(res) = site_links::handle_action(self, id, &t)? {
            return Ok(res);
        }

        let game_id = self
            .rt
            .block_on(api::ensure_game(&req.context))
            .map_err(|e| rpc_err(&e))?
            .ok_or_else(|| rpc_err(t.pick("Jogo não identificado.", "Game not identified.")))?;
        self.sync_active_game(&game_id);

        if let Some(res) = backup::handle_game_action(self, &game_id, id, &val, &t)? {
            return Ok(res);
        }
        if let Some(res) = game_management::handle_action(self, &game_id, id, &t)? {
            return Ok(res);
        }
        if let Some(res) = mods_tab::handle_action(self, &game_id, id, &val, &t)? {
            return Ok(res);
        }
        if let Some(res) = install_sequence::handle_action(self, &game_id, id, &t)? {
            return Ok(res);
        }
        if let Some(res) = mod_dialogs::handle_action(self, &game_id, id, &val, &t)? {
            return Ok(res);
        }
        if let Some(res) = catalog::browse::handle_action(self, &game_id, id, &val, &t)? {
            return Ok(res);
        }
        if let Some(res) = catalog::detail::handle_action(self, &game_id, id, &t)? {
            return Ok(res);
        }
        if let Some(res) = catalog::queue_dialog::handle_action(self, &game_id, id, &val, &t)? {
            return Ok(res);
        }
        if let Some(res) = downloads_tab::handle_action(self, &game_id, id, &val, &t)? {
            return Ok(res);
        }
        if let Some(res) = order_tab::handle_action(self, &game_id, id, &val, &t)? {
            return Ok(res);
        }
        if let Some(res) = profiles_tab::handle_action(self, &game_id, id, &val)? {
            return Ok(res);
        }
        if let Some(res) = dialogs::profiles::handle_action(self, &game_id, id, &val, &t)? {
            return Ok(res);
        }
        if let Some(res) = dialogs::logs::handle_action(self, &game_id, id, &val, &t)? {
            return Ok(res);
        }
        if let Some(res) = dialogs::collection::handle_action(self, &game_id, id, &val, &t)? {
            return Ok(res);
        }
        if let Some(res) = dialogs::saves::handle_action(self, &game_id, id, &val, &t)? {
            return Ok(res);
        }
        if let Some(res) = dialogs::game_checks::handle_action(self, &game_id, id, &val, &t)? {
            return Ok(res);
        }
        if let Some(res) = advanced_tab::handle_action(self, &game_id, id, &val, &t)? {
            return Ok(res);
        }

        Ok(json!({"ok": true}))
    }
}
