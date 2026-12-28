//! Plugin load order of the Bethesda games: LOOT rules, groups, ghost and light flags.
use crate::commands::api::{self, GameView};
use crate::native::{
    controls::{arrows, button, row, section, switch, text},
    local_time, rpc_err, safe_id,
    state::PluginsDraft,
    Service, UiText,
};
use peligames_addon_kit::{
    native_ui::{Choice, Control, Section},
    protocol::RpcError,
};
use serde_json::{json, Value};
use std::path::Path;

pub(super) fn sections(
    t: &UiText,
    game: &GameView,
    view: &Value,
    loot: Option<&Value>,
    draft: &PluginsDraft,
) -> Vec<Section> {
    let plugins = view["plugins"].as_array().map_or(&[][..], Vec::as_slice);
    let query = draft.query.trim().to_ascii_lowercase();
    let mut controls = vec![
        Control::Toolbar {
            text: totals(t, view),
            controls: vec![button(
                "plugins.open_list",
                t.pick("Abrir arquivo de ordem", "Open load order file"),
                view["list"].as_str().is_some_and(|path| !path.is_empty()),
            )],
        },
        Control::Input {
            id: "plugins.search".into(),
            label: String::new(),
            placeholder: t.pick("Buscar plugin", "Search plugins").into(),
            value: draft.query.clone(),
            submit_label: String::new(),
            enabled: true,
        },
    ];
    let first_card = controls.len();
    controls.extend(plugins.iter().enumerate().filter_map(|(position, plugin)| {
        let name = plugin["name"].as_str().unwrap_or("");
        (query.is_empty() || name.to_ascii_lowercase().contains(&query))
            .then(|| card(t, game, view, plugins, position, draft))
    }));
    if controls.len() == first_card {
        controls.push(text(t.pick("Nenhum plugin encontrado.", "No plugins found.")));
    }
    vec![section("", sorting(t, game, view, loot)), section(t.pick("Plugins", "Plugins"), controls)]
}

/// LOOT in one place: the list it needs and what is done with it.
fn sorting(t: &UiText, game: &GameView, view: &Value, loot: Option<&Value>) -> Vec<Control> {
    let ready = view["loot"] == true;
    let mut rows = vec![row(
        t.pick("Ordenar sozinho", "Sort automatically"),
        t.pick(
            "Usa a lista recomendada do LOOT sempre que os mods mudam.",
            "Uses LOOT's recommended list whenever the mods change.",
        ),
        vec![
            switch("plugins.autosort", view["autosort"] == true, !game.running),
            button("plugins.sort_now.primary", t.pick("Ordenar agora", "Sort now"), !game.running && ready),
        ],
    )];
    if let Some(loot) = loot {
        let date = loot["updated"].as_u64().and_then(|seconds| local_time::date(seconds, t.pt));
        let state = match &date {
            Some(date) => format!("{} {date}.", t.pick("Baixada em", "Downloaded on")),
            None => t.pick("Ainda não baixada: ela é necessária para ordenar.", "Not downloaded yet: sorting needs it.").into(),
        };
        let action = if date.is_some() { t.pick("Atualizar", "Update") } else { t.pick("Baixar", "Download") };
        rows.push(row(
            t.pick("Lista de ordem recomendada (LOOT)", "Recommended order list (LOOT)"),
            &state,
            vec![button("order.loot.update", action, !game.running)],
        ));
    }
    rows
}

fn totals(t: &UiText, view: &Value) -> String {
    let used = |kind: usize, limit: u64| {
        format!("{}/{}", view["counts"][kind].as_u64().unwrap_or(0), view["limits"][kind].as_u64().unwrap_or(limit))
    };
    let mut totals = vec![format!("{}: {}", t.pick("Plugins ativos", "Active plugins"), used(0, 254))];
    if view["light"] == true {
        totals.push(format!("{}: {}", t.pick("Leves (ESL)", "Light (ESL)"), used(1, 4096)));
    }
    if view["medium"] == true {
        totals.push(format!("{}: {}", t.pick("Médios", "Medium"), used(2, 256)));
    }
    totals.join(" · ")
}

fn card(t: &UiText, game: &GameView, view: &Value, plugins: &[Value], position: usize, draft: &PluginsDraft) -> Control {
    let plugin = &plugins[position];
    let name = plugin["name"].as_str().unwrap_or("");
    let sid = safe_id(name);
    let enabled = plugin["enabled"] == true;
    let native = plugin["native"] == true;
    let open = draft.open_plugin.as_deref() == Some(name);
    let mut actions = vec![Control::ToolButton {
        id: format!("plugins.expand.{sid}"),
        icon: "library-info".into(),
        label: if open { t.pick("Recolher", "Collapse") } else { t.pick("Detalhes", "Details") }.into(),
        active: open,
        enabled: true,
    }];
    if view["autosort"] != true && !native {
        let movable = |other: Option<&Value>| other.is_some_and(|other| other["native"] != true);
        let above = movable(position.checked_sub(1).and_then(|above| plugins.get(above)));
        actions.extend(arrows(t, "order.plugin", &sid, above, movable(plugins.get(position + 1)), !game.running));
    }
    Control::ExpandableItem {
        id: format!("plugins.card.{sid}"),
        header: Box::new(Control::Item {
            badge: Some(plugin["index"].as_str().unwrap_or("—").into()),
            leading: vec![Control::Check {
                id: format!("order.plugin.toggle.{sid}"),
                label: String::new(),
                hint: String::new(),
                enabled: !game.running && !native,
                checked: enabled,
            }],
            title: name.into(),
            subtitle: flags(t, plugin).join(" · "),
            accent: (!enabled).then_some(false),
            actions,
            reorder: None,
        }),
        body: open.then(|| details(t, game, view, plugins, plugin, draft)),
    }
}

/// What the closed card says about a plugin.
fn flags(t: &UiText, plugin: &Value) -> Vec<String> {
    let mut flags =
        vec![plugin["managed"].as_str().unwrap_or(t.pick("Fora do PeliGames", "Outside PeliGames")).to_owned()];
    for (field, label) in [
        ("native", t.pick("do jogo", "built-in")),
        ("ghost", t.pick("escondido do jogo (Ghost)", "hidden from the game (Ghost)")),
        ("master", "Master"),
        ("light", t.pick("leve (ESL)", "light (ESL)")),
        ("medium", t.pick("médio", "medium")),
        ("archive", "BSA"),
    ] {
        if plugin[field] == true {
            flags.push(label.into());
        }
    }
    if let Some(group) = plugin["group"].as_str().filter(|group| !group.is_empty()) {
        flags.push(format!("{}: {group}", t.pick("Grupo", "Group")));
    }
    let listed = ["missing", "incompatible", "dirty", "requires"]
        .iter()
        .map(|field| plugin[*field].as_array().map_or(0, Vec::len))
        .sum::<usize>();
    let messages =
        plugin["messages"].as_array().into_iter().flatten().filter(|message| message["kind"] != "say").count();
    if listed + messages > 0 {
        flags.push(format!("{}: {}", t.pick("Avisos", "Warnings"), listed + messages));
    }
    flags
}

fn rule_label<'a>(t: &UiText, kind: &'a str) -> &'a str {
    match kind {
        "after" => t.pick("Carregar depois de", "Load after"),
        "requires" => t.pick("Precisa de", "Requires"),
        "incompatible" => t.pick("Não funciona com", "Incompatible with"),
        other => other,
    }
}

fn details(
    t: &UiText,
    game: &GameView,
    view: &Value,
    plugins: &[Value],
    plugin: &Value,
    draft: &PluginsDraft,
) -> Vec<Control> {
    let name = plugin["name"].as_str().unwrap_or("");
    let sid = safe_id(name);
    let mut body = Vec::new();
    for (field, label) in [
        ("masters", t.pick("Plugins de que depende", "Masters")),
        ("missing", t.pick("Dependências que faltam", "Missing masters")),
        ("requires", t.pick("Requisitos", "Requirements")),
        ("incompatible", t.pick("Incompatibilidades", "Incompatibilities")),
        ("dirty", t.pick("Registros para revisar", "Records to review")),
    ] {
        let names: Vec<&str> = plugin[field].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
        if !names.is_empty() {
            body.push(Control::Text { label: label.into(), text: names.join(", ") });
        }
    }
    for message in plugin["messages"].as_array().into_iter().flatten().filter_map(|message| message["text"].as_str()) {
        body.push(Control::Text { label: "LOOT".into(), text: message.into() });
    }

    body.push(Control::Heading { text: t.pick("Ajustes avançados", "Advanced settings").into() });
    for rule in plugin["rules"].as_array().into_iter().flatten() {
        let kind = rule["kind"].as_str().unwrap_or("after");
        let target = rule["plugin"].as_str().unwrap_or("");
        body.push(row(
            &format!("{} {target}", rule_label(t, kind)),
            "",
            vec![Control::Button {
                id: format!("plugins.rule_del.{sid}.{kind}.{}", safe_id(target)),
                label: t.pick("Remover", "Remove").into(),
                enabled: true,
                danger: true,
                confirmation: None,
            }],
        ));
    }
    let choice = |value: &str, label: &str| Choice { value: value.into(), label: label.into() };
    body.push(Control::Inline {
        controls: vec![
            Control::Select {
                id: "plugins.rule_kind".into(),
                label: t.pick("Nova regra", "New rule").into(),
                value: draft.rule_kind.clone(),
                choices: ["after", "requires", "incompatible"].map(|kind| choice(kind, rule_label(t, kind))).into(),
                enabled: true,
            },
            Control::Select {
                id: "plugins.rule_target".into(),
                label: "Plugin".into(),
                value: draft.rule_target.clone(),
                choices: std::iter::once(choice("", t.pick("Escolha um plugin", "Choose a plugin")))
                    .chain(
                        plugins
                            .iter()
                            .filter_map(|other| other["name"].as_str())
                            .filter(|other| *other != name)
                            .map(|other| choice(other, other)),
                    )
                    .collect(),
                enabled: true,
            },
            button(
                &format!("plugins.rule_add.{sid}"),
                t.pick("Adicionar regra", "Add rule"),
                !draft.rule_target.is_empty(),
            ),
        ],
    });
    body.push(Control::Select {
        id: format!("plugins.set_group.{sid}"),
        label: t.pick("Grupo do LOOT", "LOOT group").into(),
        value: plugin["group"].as_str().unwrap_or("").to_string(),
        choices: std::iter::once(choice("", t.pick("Padrão do LOOT", "LOOT default")))
            .chain(
                view["groups"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str)
                    .map(|group| choice(group, group)),
            )
            .collect(),
        enabled: true,
    });
    body.push(Control::Input {
        id: "plugins.new_group".into(),
        label: t.pick("Criar um grupo", "Create a group").into(),
        placeholder: t.pick("Nome do grupo", "Group name").into(),
        value: String::new(),
        submit_label: t.pick("Criar", "Create").into(),
        enabled: true,
    });
    if plugin["native"] != true {
        body.push(Control::Inline { controls: kinds(t, game, view, plugin, &sid) });
    }
    body
}

/// Ghost hides the plugin from the game; light plugins don't use one of the 254 places.
fn kinds(t: &UiText, game: &GameView, view: &Value, plugin: &Value, sid: &str) -> Vec<Control> {
    let (next, label) = if plugin["ghost"] == true {
        ("0", t.pick("Mostrar ao jogo", "Show to the game"))
    } else {
        ("1", t.pick("Esconder do jogo (Ghost)", "Hide from the game (Ghost)"))
    };
    let mut kinds = vec![button(&format!("plugins.ghost.{sid}.{next}"), label, !game.running)];
    if view["light"] == true && plugin["managed"].is_string() {
        let (next, label) = if !plugin["light_choice"].is_null() {
            ("reset", t.pick("Voltar ao tipo original", "Back to the original type"))
        } else if plugin["light"] == true {
            ("0", t.pick("Tratar como normal", "Treat as regular"))
        } else {
            ("1", t.pick("Tratar como leve (ESL)", "Treat as light (ESL)"))
        };
        kinds.push(button(&format!("plugins.light.{sid}.{next}"), label, !game.running));
    }
    kinds
}

pub(super) fn handle_action(
    svc: &mut Service,
    game_id: &str,
    id: &str,
    val: &str,
) -> Result<Option<Value>, RpcError> {
    if let Some(sid) = id.strip_prefix("order.plugin.toggle.") {
        if let Some(name) = resolve_plugin_name(svc, game_id, sid) {
            svc.rt
                .block_on(api::set_plugin_enabled(game_id, &name, val == "true"))
                .map_err(|e| rpc_err(&e))?;
        }
        return Ok(Some(json!({ "ok": true })));
    }
    if let Some(sid) = id.strip_prefix("order.plugin.up.") {
        return move_plugin(svc, game_id, sid, true);
    }
    if let Some(sid) = id.strip_prefix("order.plugin.down.") {
        return move_plugin(svc, game_id, sid, false);
    }
    if id == "order.loot.update" {
        let game_id = game_id.to_owned();
        let job = svc.jobs.start(&svc.rt, move |_| async move {
            api::update_loot(&game_id).await?;
            Ok(json!({ "ok": true }))
        })?;
        return Ok(Some(json!({ "job": job })));
    }
    if id == "plugins.autosort" {
        svc.rt
            .block_on(api::set_plugin_autosort(game_id, val == "true"))
            .map_err(|e| rpc_err(&e))?;
        return Ok(Some(json!({ "ok": true })));
    }
    if id == "plugins.sort_now.primary" {
        svc.rt
            .block_on(api::sort_plugins(game_id))
            .map_err(|e| rpc_err(&e))?;
        return Ok(Some(json!({ "ok": true })));
    }
    if id == "plugins.open_list" {
        let view = svc
            .rt
            .block_on(api::plugins(game_id))
            .map_err(|e| rpc_err(&e))?;
        let path = view["list"]
            .as_str()
            .ok_or_else(|| rpc_err("Arquivo de ordem indisponível."))?;
        api::open_file(Path::new(path)).map_err(|e| rpc_err(&e))?;
        return Ok(Some(json!({ "ok": true })));
    }
    if id == "plugins.search" {
        svc.state.plugins.query = val.to_string();
        return Ok(Some(json!({ "ok": true })));
    }
    if let Some(sid) = id.strip_prefix("plugins.expand.") {
        if let Some(name) = resolve_plugin_name(svc, game_id, sid) {
            let draft = &mut svc.state.plugins;
            draft.open_plugin = (draft.open_plugin.as_deref() != Some(&name)).then_some(name);
        }
        return Ok(Some(json!({ "ok": true })));
    }
    if id == "plugins.rule_kind" {
        svc.state.plugins.rule_kind = val.to_string();
        return Ok(Some(json!({ "ok": true })));
    }
    if id == "plugins.rule_target" {
        svc.state.plugins.rule_target = val.to_string();
        return Ok(Some(json!({ "ok": true })));
    }
    if let Some(sid) = id.strip_prefix("plugins.rule_add.") {
        let d = &svc.state.plugins;
        if let Some(plugin) = resolve_plugin_name(svc, game_id, sid) {
            svc.rt
                .block_on(api::set_plugin_rule(
                    game_id,
                    &plugin,
                    &d.rule_kind,
                    &d.rule_target,
                    true,
                ))
                .map_err(|e| rpc_err(&e))?;
        }
        return Ok(Some(json!({ "ok": true })));
    }
    if let Some(rest) = id.strip_prefix("plugins.rule_del.") {
        let parts: Vec<&str> = rest.splitn(3, '.').collect();
        if parts.len() == 3 {
            if let (Some(p), Some(tgt)) = (
                resolve_plugin_name(svc, game_id, parts[0]),
                resolve_plugin_name(svc, game_id, parts[2]),
            ) {
                svc.rt
                    .block_on(api::set_plugin_rule(game_id, &p, parts[1], &tgt, false))
                    .map_err(|e| rpc_err(&e))?;
            }
        }
        return Ok(Some(json!({ "ok": true })));
    }
    if let Some(sid) = id.strip_prefix("plugins.set_group.") {
        if let Some(p) = resolve_plugin_name(svc, game_id, sid) {
            let grp = (!val.is_empty()).then(|| val.to_string());
            svc.rt
                .block_on(api::set_plugin_group(game_id, &p, grp))
                .map_err(|e| rpc_err(&e))?;
        }
        return Ok(Some(json!({ "ok": true })));
    }
    if id == "plugins.new_group" {
        svc.rt
            .block_on(api::add_plugin_group(
                game_id,
                val.trim(),
                vec!["default".into()],
            ))
            .map_err(|e| rpc_err(&e))?;
        return Ok(Some(json!({ "ok": true })));
    }
    if let Some(rest) = id.strip_prefix("plugins.ghost.") {
        if let Some((sid, flg)) = rest.rsplit_once('.') {
            if let Some(p) = resolve_plugin_name(svc, game_id, sid) {
                svc.rt
                    .block_on(api::set_plugin_ghost(game_id, &p, flg == "1"))
                    .map_err(|e| rpc_err(&e))?;
            }
        }
        return Ok(Some(json!({ "ok": true })));
    }
    if let Some(rest) = id.strip_prefix("plugins.light.") {
        if let Some((sid, mode)) = rest.rsplit_once('.') {
            if let Some(p) = resolve_plugin_name(svc, game_id, sid) {
                let flag = match mode {
                    "1" => Some(true),
                    "0" => Some(false),
                    _ => None,
                };
                svc.rt
                    .block_on(api::set_plugin_light(game_id, &p, flag))
                    .map_err(|e| rpc_err(&e))?;
            }
        }
        return Ok(Some(json!({ "ok": true })));
    }
    Ok(None)
}

fn resolve_plugin_name(svc: &Service, game_id: &str, sid: &str) -> Option<String> {
    let v = svc.rt.block_on(api::plugins(game_id)).ok()?;
    v["plugins"].as_array()?.iter().find_map(|p| {
        p["name"]
            .as_str()
            .filter(|n| safe_id(n) == sid)
            .map(str::to_string)
    })
}

fn move_plugin(
    svc: &mut Service,
    game_id: &str,
    sid: &str,
    up: bool,
) -> Result<Option<Value>, RpcError> {
    let view = svc
        .rt
        .block_on(api::plugins(game_id))
        .map_err(|e| rpc_err(&e))?;
    let mut names: Vec<String> = view["plugins"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|p| p["name"].as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    if let Some(pos) = names.iter().position(|n| safe_id(n) == sid) {
        if up && pos > 0 {
            names.swap(pos, pos - 1);
        } else if !up && pos + 1 < names.len() {
            names.swap(pos, pos + 1);
        }
        svc.rt
            .block_on(api::set_plugin_order(game_id, names))
            .map_err(|e| rpc_err(&e))?;
    }
    Ok(Some(json!({ "ok": true })))
}

#[cfg(test)]
mod tests {
    use super::*;
    use peligames_addon_kit::native_ui::{self as ui, View};

    #[test]
    fn sorting_and_its_list_are_together_and_the_rest_waits_inside_the_plugin() {
        let game: GameView = serde_json::from_value(json!({
            "id": "fnv", "name": "Fallout: New Vegas", "directory": "/fixture/game",
            "platform": "proton", "compat_data": "/fixture/prefix", "proton": "",
            "nexus_domain": "newvegas", "adapter": "deployment", "running": false,
            "deploy_method": "copy", "load_order_kind": "bethesda", "saves_supported": true,
            "game_tools": ["FNVEdit"], "mods": [], "detected_mods": [], "frameworks": [],
        }))
        .unwrap();
        let t = UiText::from_lang("pt-BR");
        let plugins = json!({
            "plugins": [
                {"name": "FalloutNV.esm", "enabled": true, "native": true, "index": "00"},
                {"name": "First.esp", "enabled": true, "index": "01", "rules": [{"kind": "after", "plugin": "Second.esp"}]},
                {"name": "Second.esp", "enabled": true, "index": "02"},
            ],
            "counts": [3, 0, 0], "limits": [255, 4096, 256], "loot": false,
        });
        let build = |draft: &PluginsDraft, loot: Value| {
            let view = View {
                title: "Nexus Mods".into(),
                notice: None,
                refresh_ms: None,
                select_category: None,
                subpage: None,
                categories: vec![crate::native::controls::category(
                    "order", "Order", "list", "", sections(&t, &game, &plugins, Some(&loot), draft),
                )],
            };
            ui::validate(&view).unwrap();
            serde_json::to_string(&view).unwrap()
        };
        let mut draft = PluginsDraft::default();
        let closed = build(&draft, json!({"supported": true, "updated": null}));
        for expected in ["plugins.autosort", "order.loot.update", "Ainda não baixada", "FalloutNV.esm"] {
            assert!(closed.contains(expected), "{expected}");
        }
        assert!(!closed.contains("plugins.rule_kind") && !closed.contains("Ghost"));
        // The game's own plugins never move, and neither does one past them.
        assert!(!closed.contains("order.plugin.up.First.esp") && closed.contains("order.plugin.down.First.esp"));
        assert!(closed.contains("order.plugin.up.Second.esp") && !closed.contains("order.plugin.down.Second.esp"));

        draft.open_plugin = Some("First.esp".into());
        let open = build(&draft, json!({"supported": true, "updated": 1760000000_u64}));
        for expected in ["Baixada em ", "Ajustes avançados", "Carregar depois de Second.esp", "plugins.ghost.First.esp.1"] {
            assert!(open.contains(expected), "{expected}");
        }
    }
}
