//! Per-game installation review. Downloads and deployment priorities are independent.
use super::{
    catalog::{browse::effective_domain, queue_graph::parse_nexus_mod_link},
    mod_dialogs, rpc_err,
    state::{FomodDraft, Subpage},
    Service, UiText,
};
use crate::commands::{api::{self, GameView, ModView}, nexus_busy};
use peligames_addon_kit::{
    native_ui::{Control, Section, StatusTone},
    protocol::RpcError,
};
use serde_json::{json, Value};
use std::{
    collections::BTreeSet,
    sync::{Arc, Mutex},
};

const MAX_STEPS: usize = 24;
const CLOSE: &str = "install.review.close";
const APPLY: &str = "install.review.apply.primary";
const CONTINUE: &str = "install.review.options.primary";

pub(super) struct Sequence {
    pub(super) background: Option<Subpage>,
    order: Vec<String>,
    index: usize,
}
impl Sequence {
    fn current(&self) -> &str {
        &self.order[self.index]
    }
}

fn optional(notes: &str) -> bool {
    notes
        .split(|c: char| !c.is_alphabetic())
        .any(|word| word.eq_ignore_ascii_case("optional") || word.eq_ignore_ascii_case("opcional"))
}

fn required(game: &GameView, item: &ModView) -> Vec<(String, u64, String, String)> {
    let domain = effective_domain(game);
    item.requirements
        .items
        .iter()
        .filter_map(|req| {
            if req.kind != "nexus" || optional(&req.notes) {
                return None;
            }
            let url = req.url.as_deref()?;
            let (target, id) = parse_nexus_mod_link(url)?;
            (target.eq_ignore_ascii_case(&domain) && item.mod_id != Some(id))
                .then(|| (target, id, req.name.clone(), url.to_owned()))
        })
        .collect()
}

fn local<'a>(game: &'a GameView, domain: &str, id: u64) -> Option<&'a ModView> {
    game.mods
        .iter()
        .filter(|item| {
            item.mod_id == Some(id)
                && item
                    .domain
                    .as_deref()
                    .is_some_and(|d| d.eq_ignore_ascii_case(domain))
        })
        .min_by_key(|item| (!item.installed, !item.enabled))
}

fn active(item: &ModView) -> bool {
    item.installed && item.enabled
}

fn satisfied(game: &GameView, domain: &str, id: u64) -> bool {
    local(game, domain, id).is_some_and(active)
        || game
            .detected_mods
            .iter()
            .any(|item| item.mod_id == Some(id) && item.enabled)
        || game
            .frameworks
            .iter()
            .any(|item| item.mod_id == id && item.installed)
}

struct Planner<'a> {
    t: &'a UiText,
    service: &'a Service,
    game: &'a GameView,
    visiting: BTreeSet<String>,
    order: Vec<String>,
}

impl Planner<'_> {
    fn visit(&mut self, item: &ModView) -> Result<(), String> {
        if self.order.contains(&item.id) {
            return Ok(());
        }
        if !self.visiting.insert(item.id.clone()) {
            return Err(format!(
                "{}: {}",
                item.name,
                self.t.pick("os requisitos dele dependem dele mesmo.", "its requirements depend on itself.")
            ));
        }
        if self.order.len() + self.visiting.len() > MAX_STEPS {
            return Err(self.t.pick("Este mod precisa de requisitos demais para instalar de uma vez.", "This mod needs too many requirements to install at once.").into());
        }
        let mut targets: Vec<_> = required(self.game, item)
            .into_iter()
            .map(|(domain, id, _, _)| (domain, id))
            .collect();
        if !item.installed {
            let plan = self
                .service
                .rt
                .block_on(api::plan_mod(&self.game.id, &item.id, None))?;
            let domain = effective_domain(self.game);
            targets.extend(
                plan.missing
                    .into_iter()
                    .map(|framework| (domain.clone(), framework.mod_id)),
            );
        }
        for (domain, id) in targets {
            if satisfied(self.game, &domain, id) {
                continue;
            }
            if let Some(dependency) = local(self.game, &domain, id).filter(|dep| dep.id != item.id)
            {
                self.visit(dependency)?;
            }
        }
        self.visiting.remove(&item.id);
        self.order.push(item.id.clone());
        Ok(())
    }
}

/// Installing is all that is left: no requirement to get, option to choose or game file to replace.
async fn nothing_to_decide(game: &GameView, item: &ModView) -> bool {
    !item.installed
        && item.requirements.complete
        && unmet(game, item).is_empty()
        && api::plan_mod(&game.id, &item.id, None).await.is_ok_and(|plan| {
            plan.missing.is_empty() && plan.issues.is_empty() && plan.originals.is_empty() && plan.fomod.is_none()
        })
}

/// The game and one of its mods, when it can be installed now.
async fn installable(game_id: &str, mod_id: &str, t: &UiText) -> Result<(GameView, ModView), String> {
    let game = api::get_game(game_id).await?.ok_or(t.pick("Jogo não encontrado.", "Game not found."))?;
    if game.running {
        return Err(t.pick("Feche o jogo antes de instalar mods.", "Close the game before installing mods.").into());
    }
    let item = game.mods.iter().find(|item| item.id == mod_id).cloned();
    let item = item.ok_or(t.pick("Mod não encontrado.", "Mod not found."))?;
    Ok((game, item))
}

/// What the pages still have to show when the work in the background ends.
#[derive(Default)]
enum Next {
    #[default]
    Nothing,
    Review(String),
    Tell(String),
}

/// Reading a large package takes long, so everything up to the installation runs as one job.
pub(crate) struct Arrival {
    pub(super) job: u64,
    game_id: String,
    t: UiText,
    next: Arc<Mutex<Next>>,
}

fn begin<F>(service: &mut Service, game_id: &str, t: &UiText, work: impl FnOnce(Arc<Mutex<Next>>) -> F) -> Result<Option<Value>, RpcError>
where
    F: std::future::Future<Output = Result<(), String>> + Send + 'static,
{
    let next = Arc::default();
    let job = super::deployment_job::run(service, work(Arc::clone(&next)))?;
    service.arrival = Some(Arrival { job, game_id: game_id.into(), t: *t, next });
    Ok(Some(json!({ "job": job })))
}

pub(super) fn arrived(service: &mut Service, arrival: Arrival) {
    let next = arrival.next.lock().map(|mut next| std::mem::take(&mut *next)).unwrap_or_default();
    service.state.note = match next {
        Next::Nothing => return,
        Next::Tell(note) => Some(note),
        Next::Review(mod_id) => prepare(service, &arrival.game_id, &mod_id, &arrival.t).err().map(|error| only_listed(arrival.t, &error)),
    };
}

fn only_listed(t: UiText, reason: &str) -> String {
    format!("{} {reason}", t.pick("O mod está na lista, mas ainda não foi instalado.", "The mod is in the list, but not installed yet."))
}

async fn install_or_review(game_id: &str, mod_id: String, t: UiText, next: &Mutex<Next>) -> Result<(), String> {
    let (game, item) = installable(game_id, &mod_id, &t).await?;
    if nothing_to_decide(&game, &item).await {
        return api::install_mod(game_id, &mod_id, None).await;
    }
    if let Ok(mut next) = next.lock() {
        *next = Next::Review(mod_id);
    }
    Ok(())
}

/// Installs a mod of the list, asking for a review only when there is something in it to decide.
pub(super) fn start(service: &mut Service, game_id: &str, mod_id: &str, t: &UiText) -> Result<Option<Value>, RpcError> {
    let (game, mod_id, text) = (game_id.to_owned(), mod_id.to_owned(), *t);
    begin(service, game_id, t, |next| async move {
        nexus_busy::long(install_or_review(&game, mod_id, text, &next)).await
    })
}

/// Runs what adds a mod to the list and goes on to install it. The mod is already in the list
/// when the installation cannot start, so the reason is told without failing the action.
pub(super) fn bring_and_start(
    service: &mut Service,
    game_id: &str,
    t: &UiText,
    bring: impl std::future::Future<Output = Result<(), String>> + Send + 'static,
) -> Result<Option<Value>, RpcError> {
    let (game, text) = (game_id.to_owned(), *t);
    begin(service, game_id, t, |next| async move {
        let known = mod_ids(&game).await?;
        bring.await?;
        let added = mod_ids(&game).await?.into_iter().find(|id| !known.contains(id));
        let note = match added {
            None => text.pick("Esse arquivo já estava na lista de mods.", "That file was already in the mod list.").into(),
            Some(id) => match nexus_busy::long(install_or_review(&game, id, text, &next)).await {
                Ok(()) => return Ok(()),
                Err(error) => only_listed(text, &error),
            },
        };
        if let Ok(mut next) = next.lock() {
            *next = Next::Tell(note);
        }
        Ok(())
    })
}

async fn mod_ids(game_id: &str) -> Result<BTreeSet<String>, String> {
    let game = api::get_game(game_id).await?;
    Ok(game.into_iter().flat_map(|game| game.mods).map(|item| item.id).collect())
}

/// Works out the steps of the installation and opens their review.
fn prepare(service: &mut Service, game_id: &str, mod_id: &str, t: &UiText) -> Result<(), String> {
    let (game, item) = service.rt.block_on(installable(game_id, mod_id, t))?;
    let mut planner = Planner {
        t,
        service,
        game: &game,
        visiting: BTreeSet::new(),
        order: Vec::new(),
    };
    planner.visit(&item)?;
    let order = planner.order;
    service.state.install_sequence = Some(Sequence {
        background: service.state.subpage.take(),
        order,
        index: 0,
    });
    Ok(())
}

fn unmet(game: &GameView, item: &ModView) -> Vec<(String, String)> {
    required(game, item)
        .into_iter()
        .filter(|(domain, id, _, _)| !satisfied(game, domain, *id))
        .map(|(_, _, name, url)| (name, url))
        .collect()
}

pub(super) fn finished_step(service: &mut Service) {
    service.state.subpage = None;
    if let Some(sequence) = &mut service.state.install_sequence {
        sequence.index += 1;
        if sequence.index == sequence.order.len() {
            close(service);
        }
    }
}

fn close(service: &mut Service) {
    if let Some(sequence) = service.state.install_sequence.take() {
        service.state.subpage = sequence.background;
    }
}

pub(super) fn handle_action(
    service: &mut Service,
    game_id: &str,
    id: &str,
    t: &UiText,
) -> Result<Option<Value>, RpcError> {
    if id == CLOSE {
        close(service);
        return Ok(Some(json!({ "ok": true })));
    }
    if !matches!(id, APPLY | CONTINUE) {
        return Ok(None);
    }
    let Some(sequence) = &service.state.install_sequence else {
        return Ok(None);
    };
    let mod_id = sequence.current().to_owned();
    let game = service
        .rt
        .block_on(api::get_game(game_id))
        .map_err(|e| rpc_err(&e))?
        .ok_or_else(|| rpc_err(t.pick("Jogo não encontrado.", "Game not found.")))?;
    let item = game
        .mods
        .iter()
        .find(|m| m.id == mod_id)
        .ok_or_else(|| rpc_err(t.pick("Mod não encontrado.", "Mod not found.")))?;
    if game.running || !unmet(&game, item).is_empty() {
        return Err(rpc_err(t.pick(
            "Feche o jogo e instale os requisitos que faltam antes de avançar.",
            "Close the game and install the missing requirements first.",
        )));
    }
    if item.installed {
        if !item.enabled {
            let game_id = game_id.to_owned();
            return super::deployment_job::start(service, true, async move {
                api::set_mod_enabled(&game_id, &mod_id, true).await
            });
        }
        finished_step(service);
        return Ok(Some(json!({ "ok": true })));
    }
    let plan = service
        .rt
        .block_on(api::plan_mod(game_id, &mod_id, None))
        .map_err(|e| rpc_err(&e))?;
    if !plan.missing.is_empty() {
        return Err(rpc_err(t.pick(
            "Instale os componentes que este mod exige antes de avançar.",
            "Install the components this mod needs first.",
        )));
    }
    if !plan.issues.is_empty() {
        service.state.subpage = Some(Subpage::ManualRoot {
            mod_id,
            source: String::new(),
        });
    } else if plan.fomod.is_some() || !plan.originals.is_empty() {
        service.state.subpage = Some(Subpage::Fomod(FomodDraft {
            mod_id,
            mod_name: item.name.clone(),
            step: 0,
            selected: plan.selection.into_iter().collect(),
            selection_initialized: true,
        }));
    } else {
        let game_id = game_id.to_owned();
        return super::deployment_job::start(service, true, async move {
            api::install_mod(&game_id, &mod_id, None).await
        });
    }
    Ok(Some(json!({ "ok": true })))
}

pub(super) fn dialog_section(t: &UiText, service: &Service, game: &GameView) -> Option<Section> {
    let sequence = service.state.install_sequence.as_ref()?;
    let mut controls = Vec::new();
    let mut footer = Vec::new();
    let current = game.mods.iter().find(|item| item.id == sequence.current());
    for (index, id) in sequence.order.iter().enumerate() {
        let item = game.mods.iter().find(|item| &item.id == id);
        let (icon, tone, status) = if index < sequence.index {
            (
                "connection-check",
                StatusTone::Success,
                t.pick("Concluído", "Done"),
            )
        } else if index == sequence.index {
            (
                "download",
                StatusTone::Accent,
                t.pick("Etapa atual", "Current step"),
            )
        } else {
            (
                "download",
                StatusTone::Muted,
                t.pick("Aguardando", "Waiting"),
            )
        };
        controls.push(Control::StatusCard {
            icon: icon.into(),
            tone,
            title: format!(
                "{}. {}",
                index + 1,
                item.map_or(id.as_str(), |item| item.name.as_str())
            ),
            subtitle: format!(
                "{} · {status}",
                if index + 1 == sequence.order.len() {
                    t.pick("Mod principal", "Main mod")
                } else {
                    t.pick("Requisito", "Requirement")
                }
            ),
            body: Vec::new(),
            actions: Vec::new(),
        });
    }
    let editor = match &service.state.subpage {
        Some(Subpage::Fomod(draft)) => {
            Some(mod_dialogs::fomod_subpage(t, &service.rt, game, draft))
        }
        Some(Subpage::ManualRoot { mod_id, source }) => Some(mod_dialogs::manual_root_subpage(
            t,
            &service.rt,
            game,
            mod_id,
            source,
        )),
        _ => None,
    };
    if let Some(editor) = editor {
        for control in editor
            .sections
            .into_iter()
            .flat_map(|section| section.controls)
        {
            if matches!(&control, Control::Button { id, .. } if id == "mods.fomod.apply.primary") {
                footer.push(control);
            } else {
                controls.push(control);
            }
        }
    } else if let Some(item) = current {
        let mut missing = unmet(game, item);
        let mut options = false;
        let mut can_apply = !game.running;
        if !item.requirements.complete {
            controls.push(Control::Text {
                label: String::new(),
                text: t
                    .pick(
                        "Alguns requisitos precisam ser conferidos na página do mod.",
                        "Review unverified requirements on the mod page.",
                    )
                    .into(),
            });
        }
        if !item.installed {
            match service.rt.block_on(api::plan_mod(&game.id, &item.id, None)) {
                Ok(plan) => {
                    for framework in plan.missing {
                        if !missing.iter().any(|(_, url)| url == &framework.url) {
                            missing.push((framework.name, framework.url));
                        }
                    }
                    options = plan.fomod.is_some()
                        || !plan.originals.is_empty()
                        || !plan.issues.is_empty();
                }
                Err(error) => {
                    can_apply = false;
                    controls.push(Control::Text {
                        label: String::new(),
                        text: error.chars().take(500).collect(),
                    });
                }
            }
        }
        can_apply &= missing.is_empty();
        for (name, url) in missing.into_iter().take(MAX_STEPS) {
            controls.push(Control::Row {
                label: name,
                text: t
                    .pick(
                        "Instale este requisito antes de avançar.",
                        "Install this requirement before continuing.",
                    )
                    .into(),
                controls: url
                    .starts_with("https://")
                    .then(|| Control::Link {
                        label: t.pick("Abrir requisito", "Open requirement").into(),
                        url,
                    })
                    .into_iter()
                    .collect(),
            });
        }
        let action = if options {
            t.pick("Escolher opções", "Choose options")
        } else if item.installed {
            t.pick("Ativar", "Enable")
        } else {
            t.pick("Instalar", "Install")
        };
        footer.push(Control::Button {
            id: if options { CONTINUE } else { APPLY }.into(),
            label: format!("{action} ({}/{})", sequence.index + 1, sequence.order.len()),
            enabled: can_apply,
            danger: false,
            confirmation: None,
        });
    }
    Some(Section {
        title: String::new(),
        columns: false,
        controls: vec![Control::Dialog {
            title: t.pick("Revisar instalação", "Review installation").into(),
            icon: "download".into(),
            close_id: CLOSE.into(),
            close_label: t.pick("Fechar", "Close").into(),
            wide: sequence.order.len() > 5,
            controls,
            footer,
        }],
    })
}

#[cfg(test)]
mod tests;
