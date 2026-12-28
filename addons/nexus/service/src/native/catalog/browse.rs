//! Catálogo Nexus (visual media grid, feed pills, game matcher, search + URL/ID lookup, pagination).
use super::{plain_text::plain_text, queue_graph::parse_nexus_mod_link};
use crate::commands::api::{self, AccountState, GameView};
use crate::native::{
    Service, UiState, UiText, rpc_err,
    state::{DetailDraft, Subpage},
};
use peligames_addon_kit::native_ui::{
    Choice, Control, MediaCard, Section, Subpage as UiSubpage,
};
use serde_json::{Value, json};

pub(crate) fn subpage(
    t: &UiText,
    state: &mut UiState,
    rt: &tokio::runtime::Runtime,
    game: &GameView,
    account: &AccountState,
) -> UiSubpage {
    let mut domain = effective_domain(game);
    if account.account.is_some() && domain.is_empty() && !state.catalog.auto_match_attempted {
        state.catalog.auto_match_attempted = true;
        if let Ok(Value::Array(games)) = rt.block_on(api::catalog_games()) {
            if let Some(matched) = matching_catalog_game(&games, &game.name) {
                if rt.block_on(api::set_domain(&game.id, &matched)).is_ok() {
                    domain = matched;
                }
            }
        }
    }
    ensure_loaded(state, rt, &domain, account);

    let mut sections = Vec::new();
    if account.account.is_none() {
        sections.push(Section {
            title: String::new(),
            columns: false,
            controls: vec![crate::native::connection::account_gate_callout(t, account)],
        });
    } else if game.adapter.is_empty() {
        // A game with a mod module already knows its page on Nexus.
        sections.push(crate::native::controls::section("", vec![association(t, game, &domain)]));
    }

    if account.account.is_some() && !domain.is_empty() {
        sections.push(Section {
            title: String::new(),
            columns: false,
            controls: vec![
                Control::Inline {
                    controls: vec![
                        Control::PillTabs {
                            id: "catalog.feed".into(),
                            value: state.catalog.feed.clone(),
                            choices: vec![
                                Choice { value: "all".into(), label: t.pick("Todos", "All").into() },
                                Choice { value: "trending".into(), label: t.pick("Em destaque", "Trending").into() },
                                Choice { value: "latest_added".into(), label: t.pick("Novos", "New").into() },
                                Choice { value: "latest_updated".into(), label: t.pick("Atualizados", "Updated").into() },
                                Choice { value: "most_downloaded".into(), label: t.pick("Mais baixados", "Most downloaded").into() },
                            ],
                            enabled: true,
                        },
                        Control::Link {
                            label: t.pick("Catálogo completo no site", "Full site catalog").into(),
                            url: format!("https://www.nexusmods.com/{domain}/mods/"),
                        },
                    ],
                },
                Control::Split {
                    left_percent: 50,
                    left: vec![Control::Input {
                        id: "catalog.search".into(),
                        label: String::new(),
                        placeholder: t.pick("Buscar mods ou colar um link", "Search mods or paste a link").into(),
                        value: state.catalog.search.clone(),
                        submit_label: String::new(),
                        enabled: true,
                    }],
                    right: vec![Control::Input {
                        id: "catalog.lookup".into(),
                        label: String::new(),
                        placeholder: t.pick("Link ou número do mod", "Mod link or number").into(),
                        value: state.catalog.lookup_ref.clone(),
                        submit_label: t.pick("Abrir", "Open").into(),
                        enabled: true,
                    }],
                },
            ],
        });

        let paged = !state.catalog.search.is_empty()
            || matches!(state.catalog.feed.as_str(), "all" | "most_downloaded");
        let page_sz = state.catalog.page_size.max(20) as usize;
        let visible: Vec<&Value> = if paged {
            state.catalog.mods.iter().collect()
        } else {
            let start = (state.catalog.page.saturating_sub(1) as usize) * page_sz;
            state.catalog.mods.iter().skip(start).take(page_sz).collect()
        };

        let mut grid_controls = Vec::new();
        if let Some(err) = &state.catalog.load_error {
            grid_controls.push(Control::Row {
                label: t.pick("O catálogo não abriu", "The catalog didn't open").into(),
                text: err.clone(),
                controls: vec![Control::Button {
                    id: "catalog.reload".into(),
                    label: t.pick("Tentar novamente", "Try again").into(),
                    enabled: true,
                    danger: false,
                    confirmation: None,
                }],
            });
        } else if visible.is_empty() {
            grid_controls.push(Control::Text {
                label: t.pick("Nenhum mod encontrado", "No mods found").into(),
                text: t.pick(
                    "Ajuste os termos de busca ou selecione outra categoria.",
                    "Try another search query or feed filter.",
                )
                .into(),
            });
        } else {
            let mut seen_mods = std::collections::BTreeSet::new();
            let cards: Vec<MediaCard> = visible
                .iter()
                .filter_map(|m| {
                    let mid = m["mod_id"].as_u64().unwrap_or(0);
                    if mid == 0 || !seen_mods.insert(mid) {
                        return None;
                    }
                    let author = m["author"].as_str().unwrap_or("");
                    let ver = m["version"].as_str().unwrap_or("");
                    let dls = m["downloads"].as_u64();
                    let summary = plain_text(m["summary"].as_str().unwrap_or(""))
                        .chars()
                        .take(360)
                        .collect();
                    Some(MediaCard {
                        id: format!("catalog.open_mod.{mid}"),
                        title: m["name"].as_str().unwrap_or("Mod").to_string(),
                        subtitle: if ver.is_empty() {
                            author.to_string()
                        } else {
                            format!("{author} · {ver}")
                        },
                        meta: dls
                            .map(|n| format!("{n} {}", t.pick("downloads", "downloads")))
                            .unwrap_or_default(),
                        summary,
                        image_url: m["picture_url"].as_str().and_then(valid_https_media_url),
                        badge: None,
                        loading: false,
                        enabled: true,
                    })
                })
                .collect();
            grid_controls.push(Control::MediaGrid { items: cards });
            let total = state.catalog.total_count.max(visible.len() as u64);
            let total_pages = ((total + page_sz as u64 - 1) / page_sz as u64).max(1) as u32;
            grid_controls.push(Control::Pagination {
                page: state.catalog.page,
                total_pages,
                prev_id: "catalog.page_prev".into(),
                next_id: "catalog.page_next".into(),
                page_size_id: Some("catalog.page_size".into()),
                page_size: Some(state.catalog.page_size.to_string()),
                page_sizes: [20, 30, 40, 50]
                    .into_iter()
                    .map(|n| Choice {
                        value: n.to_string(),
                        label: format!("{n} {}", t.pick("por página", "per page")),
                    })
                    .collect(),
                enabled: true,
            });
        }
        sections.push(Section {
            title: String::new(),
            columns: false,
            controls: grid_controls,
        });
    }

    UiSubpage {
        title: String::new(),
        subtitle: String::new(),
        breadcrumbs: vec![
            Choice { value: "catalog.close".into(), label: t.pick("Biblioteca", "Library").into() },
            Choice { value: "catalog.close".into(), label: game.name.clone() },
            Choice { value: String::new(), label: t.pick("Catálogo Nexus", "Nexus Catalog").into() },
        ],
        back_id: "catalog.close".into(),
        back_label: t.pick("Voltar ao jogo", "Back to game").into(),
        fullscreen: true,
        sections,
    }
}

fn association(t: &UiText, game: &GameView, domain: &str) -> Control {
    let state = if domain.is_empty() {
        t.pick(
            "Diga qual é este jogo no Nexus para ver os mods dele.",
            "Choose which game this is on Nexus to see its mods.",
        )
        .to_string()
    } else {
        format!("{} · nexusmods.com/{domain}", game.name)
    };
    Control::Inline {
        controls: vec![
            Control::ToolButton {
                id: "catalog.open_associate".into(),
                icon: "gamepadSearch".into(),
                label: t.pick("Escolher o jogo", "Choose the game").into(),
                enabled: true,
                active: false,
            },
            crate::native::controls::text(&state),
        ],
    }
}

pub(crate) fn associate_subpage(
    t: &UiText,
    game: &GameView,
    filter: &str,
    games: &[Value],
) -> UiSubpage {
    let q = filter.trim().to_ascii_lowercase();
    let matches: Vec<Control> = games
        .iter()
        .filter(|g| g["vortex_supported"].as_bool() == Some(true))
        .filter(|g| {
            q.is_empty()
                || g["name"].as_str().unwrap_or("").to_ascii_lowercase().contains(&q)
                || g["domain_name"].as_str().unwrap_or("").to_ascii_lowercase().contains(&q)
        })
        .take(40)
        .map(|g| {
            let dom = g["domain_name"].as_str().unwrap_or("");
            let name = g["name"].as_str().unwrap_or(dom);
            Control::Row {
                label: name.to_string(),
                text: dom.to_string(),
                controls: vec![Control::Button {
                    id: format!("catalog.pick_domain.{dom}"),
                    label: t.pick("Selecionar", "Select").into(),
                    enabled: true,
                    danger: false,
                    confirmation: None,
                }],
            }
        })
        .collect();

    let mut controls = vec![Control::Input {
        id: "catalog.assoc_filter".into(),
        label: t.pick("Qual é este jogo no Nexus?", "Which game is this on Nexus?").into(),
        placeholder: t.pick("Nome do jogo", "Game name").into(),
        value: filter.to_string(),
        submit_label: String::new(),
        enabled: true,
    }];
    if matches.is_empty() {
        controls.push(Control::Text {
            label: String::new(),
            text: t.pick("Nenhum jogo compatível encontrado.", "No matching supported game found.").into(),
        });
    } else {
        controls.extend(matches);
    }

    UiSubpage {
        title: t.pick("Escolher o jogo", "Choose the game").into(),
        subtitle: format!("{} · {}", game.name, game.directory),
        breadcrumbs: vec![
            Choice { value: "catalog.back".into(), label: t.pick("Catálogo Nexus", "Nexus Catalog").into() },
            Choice { value: String::new(), label: t.pick("Escolher o jogo", "Choose the game").into() },
        ],
        back_id: "catalog.back".into(),
        back_label: t.pick("Voltar ao catálogo", "Back to catalog").into(),
        fullscreen: true,
        sections: vec![Section {
            title: String::new(),
            columns: false,
            controls,
        }],
    }
}

pub(crate) fn effective_domain(game: &GameView) -> String {
    if !game.adapter.is_empty() {
        game.adapter.clone()
    } else {
        game.nexus_domain.clone()
    }
}

fn ensure_loaded(
    state: &mut UiState,
    rt: &tokio::runtime::Runtime,
    domain: &str,
    account: &AccountState,
) {
    if account.account.is_none() || domain.is_empty() {
        return;
    }
    let key = format!(
        "{}:{}:{}:{}:{}",
        domain, state.catalog.feed, state.catalog.page, state.catalog.page_size, state.catalog.search
    );
    if state.catalog.loaded_key.as_deref() == Some(&key) {
        return;
    }
    let paged = !state.catalog.search.is_empty()
        || matches!(state.catalog.feed.as_str(), "all" | "most_downloaded");
    let res = if paged {
        let feed = if !state.catalog.search.is_empty() && state.catalog.feed != "most_downloaded" {
            "all"
        } else {
            &state.catalog.feed
        };
        let offset = (state.catalog.page.saturating_sub(1)) * state.catalog.page_size;
        let query = (!state.catalog.search.is_empty()).then(|| state.catalog.search.clone());
        rt.block_on(api::catalog_page(
            &domain,
            feed,
            offset,
            Some(state.catalog.page_size),
            query,
        ))
        .map(|val| {
            let mods = val["mods"].as_array().cloned().unwrap_or_default();
            let total = val["total_count"].as_u64().unwrap_or(mods.len() as u64);
            (mods, total)
        })
    } else {
        rt.block_on(api::catalog_mods(&domain, &state.catalog.feed))
            .map(|val| {
                let mods = val.as_array().cloned().unwrap_or_default();
                let total = mods.len() as u64;
                (mods, total)
            })
    };

    match res {
        Ok((mods, total)) => {
            state.catalog.loaded_key = Some(key);
            state.catalog.load_error = None;
            state.catalog.mods = mods;
            state.catalog.total_count = total;
        }
        Err(err) => {
            state.catalog.loaded_key = None;
            state.catalog.load_error = Some(err.clone());
            state.error = Some(err);
        }
    }
}

pub(crate) fn handle_action(
    svc: &mut Service,
    game_id: &str,
    id: &str,
    val: &str,
    t: &UiText,
) -> Result<Option<Value>, peligames_addon_kit::protocol::RpcError> {
    if id == "catalog.close" {
        svc.state.subpage = None;
        return Ok(Some(json!({ "ok": true })));
    }
    if id == "catalog.back" {
        svc.state.subpage = Some(Subpage::Catalog);
        return Ok(Some(json!({ "ok": true })));
    }
    if id == "catalog.open_associate" {
        let games = svc
            .rt
            .block_on(api::catalog_games())
            .map_err(|e| rpc_err(&e))?
            .as_array()
            .cloned()
            .unwrap_or_default();
        let gname = svc
            .rt
            .block_on(api::get_game(game_id))
            .ok()
            .flatten()
            .map(|g| g.name)
            .unwrap_or_default();
        svc.state.subpage = Some(Subpage::AssociateGame { filter: gname, games });
        return Ok(Some(json!({ "ok": true })));
    }
    if id == "catalog.assoc_filter" {
        if let Some(Subpage::AssociateGame { filter, .. }) = &mut svc.state.subpage {
            *filter = val.to_string();
        }
        return Ok(Some(json!({ "ok": true })));
    }
    if let Some(dom) = id.strip_prefix("catalog.pick_domain.") {
        svc.rt.block_on(api::set_domain(game_id, dom)).map_err(|e| rpc_err(&e))?;
        svc.state.catalog.loaded_key = None;
        svc.state.catalog.page = 1;
        svc.state.subpage = Some(Subpage::Catalog);
        return Ok(Some(json!({ "ok": true })));
    }
    if id == "catalog.reload" {
        svc.state.catalog.loaded_key = None;
        svc.state.catalog.load_error = None;
        return Ok(Some(json!({ "ok": true })));
    }
    if id == "catalog.feed" {
        svc.state.catalog.feed = val.to_string();
        svc.state.catalog.page = 1;
        svc.state.catalog.loaded_key = None;
        return Ok(Some(json!({ "ok": true })));
    }
    // A pasted link opens the mod. A number stays a search: there are mods named after one.
    let link = id == "catalog.search" && parse_nexus_mod_link(val).is_some();
    if id == "catalog.search" && !link {
        let query: String = val.trim().chars().take(200).collect();
        if svc.state.catalog.search != query {
            svc.state.catalog.search = query;
            svc.state.catalog.page = 1;
            svc.state.catalog.loaded_key = None;
        }
        return Ok(Some(json!({ "ok": true })));
    }
    if id == "catalog.page_prev" {
        svc.state.catalog.page = svc.state.catalog.page.saturating_sub(1).max(1);
        svc.state.catalog.loaded_key = None;
        return Ok(Some(json!({ "ok": true })));
    }
    if id == "catalog.page_next" {
        svc.state.catalog.page += 1;
        svc.state.catalog.loaded_key = None;
        return Ok(Some(json!({ "ok": true })));
    }
    if id == "catalog.page_size" {
        if let Ok(sz) = val.parse::<u32>() {
            if [20, 30, 40, 50].contains(&sz) {
                svc.state.catalog.page_size = sz;
                svc.state.catalog.page = 1;
                svc.state.catalog.loaded_key = None;
            }
        }
        return Ok(Some(json!({ "ok": true })));
    }
    if id == "catalog.lookup" || link {
        let g = svc
            .rt
            .block_on(api::get_game(game_id))
            .map_err(|e| rpc_err(&e))?
            .ok_or_else(|| rpc_err(t.pick("Jogo não encontrado.", "Game not found.")))?;
        let domain = effective_domain(&g);
        let trimmed = val.trim();
        if !link {
            svc.state.catalog.lookup_ref = trimmed.to_string();
        }
        let mod_id = if let Ok(n) = trimmed.parse::<u64>() {
            n
        } else if let Some((link_dom, n)) = parse_nexus_mod_link(trimmed) {
            if link_dom != domain {
                return Err(rpc_err(t.pick("Esse link pertence a outro jogo.", "Link is for another game.")));
            }
            n
        } else {
            return Err(rpc_err(t.pick("Cole o link ou o número do mod no Nexus.", "Paste the mod's link or number on Nexus.")));
        };
        if mod_id == 0 {
            return Err(rpc_err(t.pick("Número de mod inválido.", "Invalid mod number.")));
        }
        return open_mod_detail(svc, &domain, mod_id);
    }
    if let Some(mid_str) = id.strip_prefix("catalog.open_mod.") {
        if let Ok(mod_id) = mid_str.parse::<u64>() {
            if let Some(g) = svc.rt.block_on(api::get_game(game_id)).map_err(|e| rpc_err(&e))? {
                let domain = effective_domain(&g);
                return open_mod_detail(svc, &domain, mod_id);
            }
        }
        return Ok(Some(json!({ "ok": true })));
    }
    Ok(None)
}

pub(crate) fn open_mod_detail(
    svc: &mut Service,
    domain: &str,
    mod_id: u64,
) -> Result<Option<Value>, peligames_addon_kit::protocol::RpcError> {
    let details = svc
        .rt
        .block_on(api::catalog_mod_details(domain, mod_id, None))
        .map_err(|e| rpc_err(&e))?;
    svc.state.subpage = Some(Subpage::ModDetail(DetailDraft {
        mod_id,
        details,
        show_requirements: false,
    }));
    Ok(Some(json!({ "ok": true })))
}

pub(crate) fn valid_https_media_url(url: &str) -> Option<String> {
    let after = url.strip_prefix("https://")?;
    let host_part = after.split('/').next().unwrap_or("");
    if host_part.is_empty()
        || host_part.contains('@')
        || url.len() > 2048
        || url.chars().any(char::is_control)
    {
        return None;
    }
    Some(url.to_string())
}

fn normalize_game_title(value: &str) -> String {
    value
        .replace(['™', '®', '©'], "")
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

pub(crate) fn matching_catalog_game(games: &[Value], name: &str) -> Option<String> {
    let query = normalize_game_title(name);
    if query.is_empty() {
        return None;
    }
    let mut matches = games.iter().filter_map(|g| {
        (g["vortex_supported"].as_bool() == Some(true)
            && normalize_game_title(g["name"].as_str().unwrap_or("")) == query)
            .then(|| g["domain_name"].as_str().unwrap_or("").to_string())
            .filter(|dom| !dom.is_empty())
    });
    let first = matches.next()?;
    if matches.next().is_some() {
        return None;
    }
    Some(first)
}

#[cfg(test)]
mod tests {
    use super::{matching_catalog_game, valid_https_media_url};
    use serde_json::json;

    #[test]
    fn auto_matches_game_domain_and_sanitizes_media_url() {
        let games = vec![
            json!({"name": "HELLDIVERS™ 2", "domain_name": "helldivers2", "vortex_supported": true}),
            json!({"name": "Unsupported Game", "domain_name": "bad", "vortex_supported": false}),
        ];
        assert_eq!(
            matching_catalog_game(&games, "Helldivers 2").as_deref(),
            Some("helldivers2")
        );
        assert_eq!(matching_catalog_game(&games, "Unsupported Game"), None);
        assert_eq!(
            valid_https_media_url("https://staticdelivery.nexusmods.com/mods/1/a.jpg").as_deref(),
            Some("https://staticdelivery.nexusmods.com/mods/1/a.jpg")
        );
        assert_eq!(
            valid_https_media_url("https://user:pass@evil.example/a.jpg"),
            None
        );
        assert_eq!(valid_https_media_url("http://insecure.example/a.jpg"), None);
    }
}
