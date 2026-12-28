//! Logs modal subpage: Atual | Anterior | Carregamento dos mods, open logs folder, clear, load +1000 lines, color-coded LogViewer.
use crate::commands::api::{self, GameView};
use crate::native::{
    Service, UiText, local_time, rpc_err,
    state::{LogTab, Subpage},
};
use peligames_addon_kit::native_ui::{Choice, Control, LOG_TEXT_BYTES, Section, Subpage as UiSubpage};
use serde_json::{Value, json};

/// Lines shown at first, and added each time the reader asks for more.
pub(crate) const PAGE_LINES: usize = 1000;

impl LogTab {
    /// Loader and crash logs are found by scanning folders, so they refresh less often.
    pub(crate) fn refresh_ms(&self) -> u64 {
        match self {
            LogTab::Current | LogTab::Previous => 2500,
            LogTab::Mods => 6000,
        }
    }
}

/// The end of a log, which is what matters while a game runs.
struct Tail<'a> {
    text: &'a str,
    /// Earlier lines were left out by the line limit; more can be requested.
    more: bool,
    /// Earlier lines were left out because the message has a maximum size.
    oversized: bool,
}

fn tail(content: &str, lines: usize, bytes: usize) -> Tail<'_> {
    let content = content.trim_end_matches(['\r', '\n']);
    let (mut start, mut cost, mut seen) = (content.len(), 0, 0);
    for line in content.split_inclusive('\n').rev() {
        if seen == lines {
            return Tail { text: &content[start..], more: true, oversized: false };
        }
        for (index, character) in line.char_indices().rev() {
            cost += match character {
                '"' | '\\' | '\n' | '\r' | '\t' => 2,
                // Escaped as \u00XX in the message.
                character if character.is_control() => 6,
                character => character.len_utf8(),
            };
            if cost > bytes {
                // A single line larger than the limit still shows its end.
                if seen == 0 {
                    start = content.len() - line.len() + index + character.len_utf8();
                }
                return Tail { text: &content[start..], more: false, oversized: true };
            }
        }
        start -= line.len();
        seen += 1;
    }
    Tail { text: content, more: false, oversized: false }
}

pub(crate) fn subpage(
    t: &UiText,
    game: &GameView,
    tab: &LogTab,
    limit_lines: usize,
    content: &str,
) -> UiSubpage {
    let tab_val = match tab {
        LogTab::Current => "current",
        LogTab::Previous => "previous",
        LogTab::Mods => "mods",
    };
    let shown = tail(content, limit_lines, LOG_TEXT_BYTES);

    let mut controls = vec![
        Control::PillTabs {
            id: "logs.tab".into(),
            value: tab_val.into(),
            choices: vec![
                Choice { value: "current".into(), label: t.pick("Atual", "Current").into() },
                Choice { value: "previous".into(), label: t.pick("Anterior", "Previous").into() },
                Choice { value: "mods".into(), label: t.pick("Carregamento dos mods", "Mod loading logs").into() },
            ],
            enabled: true,
        },
        Control::Inline {
            controls: vec![
                Control::Button {
                    id: "logs.open_folder".into(),
                    label: t.pick("Abrir pasta dos logs", "Open logs folder").into(),
                    enabled: true,
                    danger: false,
                    confirmation: None,
                },
                Control::Button {
                    id: "logs.clear".into(),
                    label: t.pick("Limpar logs", "Clear logs").into(),
                    enabled: tab_val != "mods",
                    danger: true,
                    confirmation: Some(
                        t.pick("Excluir logs atual e anterior deste jogo?", "Delete current and previous logs?").into(),
                    ),
                },
            ],
        },
        Control::LogViewer {
            text: shown.text.replace('\0', ""),
            copy_label: t.pick("Copiar", "Copy").into(),
            more_id: shown.more.then(|| "logs.more".into()),
            more_label: shown.more.then(|| t.pick("Carregar mais 1.000 linhas", "Load 1,000 more lines").into()),
            empty_text: t.pick("Nenhum log registrado até o momento.", "No logs recorded yet.").into(),
            actions: if limit_lines > PAGE_LINES {
                vec![Control::Button {
                    id: "logs.latest".into(),
                    label: t.pick("Mostrar últimas 1.000", "Show last 1,000").into(),
                    enabled: true,
                    danger: false,
                    confirmation: None,
                }]
            } else {
                Vec::new()
            },
        },
    ];
    if shown.oversized {
        controls.push(Control::Text {
            label: String::new(),
            text: t.pick(
                "O log é grande demais para ser mostrado inteiro aqui. O arquivo completo está na pasta dos logs.",
                "This log is too large to show in full here. The complete file is in the logs folder.",
            )
            .into(),
        });
    }
    if tab_val == "mods" {
        controls.insert(
            2,
            Control::Text {
                label: String::new(),
                text: t.pick(
                    "O que os carregadores de mods registraram e os travamentos recentes.",
                    "What the mod loaders recorded and recent crashes.",
                )
                .into(),
            },
        );
    }

    UiSubpage {
        title: t.pick("Logs", "Logs").into(),
        subtitle: game.name.clone(),
        breadcrumbs: vec![
            Choice { value: "dialog.close".into(), label: game.name.clone() },
            Choice { value: String::new(), label: "Logs".into() },
        ],
        back_id: "dialog.close".into(),
        back_label: t.pick("Fechar", "Close").into(),
        fullscreen: false,
        sections: vec![Section { title: String::new(), columns: false, controls }],
    }
}

pub(crate) fn load_content(rt: &tokio::runtime::Runtime, game_id: &str, tab: &LogTab, t: &UiText) -> String {
    let raw = match tab {
        LogTab::Current => rt.block_on(api::read_game_logs(game_id, false)),
        LogTab::Previous => rt.block_on(api::read_game_logs(game_id, true)),
        // Already includes the recent crash reports.
        LogTab::Mods => rt.block_on(api::read_loader_logs(game_id)).map(|log| with_local_dates(&log, t.pt)),
    };
    raw.unwrap_or_else(|e| format!("[ERRO] {e}"))
}

/// Replaces the `modified_unix=<seconds>` marks of loader and crash logs.
fn with_local_dates(log: &str, portuguese: bool) -> String {
    const MARK: &str = "modified_unix=";
    let mut output = String::with_capacity(log.len());
    let mut rest = log;
    while let Some(start) = rest.find(MARK) {
        output.push_str(&rest[..start]);
        rest = &rest[start + MARK.len()..];
        let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
        if digits == 0 {
            output.push_str(MARK);
            continue;
        }
        let date = rest[..digits]
            .parse::<u64>()
            .ok()
            .filter(|seconds| *seconds != 0)
            .and_then(|seconds| local_time::date_time(seconds, portuguese));
        output.push_str(date.as_deref().unwrap_or("—"));
        rest = &rest[digits..];
    }
    output.push_str(rest);
    output
}

pub(crate) fn handle_action(
    svc: &mut Service,
    game_id: &str,
    id: &str,
    val: &str,
    t: &UiText,
) -> Result<Option<Value>, peligames_addon_kit::protocol::RpcError> {
    if id == "logs.open" {
        svc.state.subpage = Some(Subpage::Logs { tab: LogTab::Current, limit_lines: PAGE_LINES });
        return Ok(Some(json!({ "ok": true })));
    }
    if id == "logs.tab" {
        let tab = match val {
            "previous" => LogTab::Previous,
            "mods" => LogTab::Mods,
            _ => LogTab::Current,
        };
        svc.state.subpage = Some(Subpage::Logs { tab, limit_lines: PAGE_LINES });
        return Ok(Some(json!({ "ok": true })));
    }
    if matches!(id, "logs.more" | "logs.latest") {
        if let Some(Subpage::Logs { limit_lines, .. }) = &mut svc.state.subpage {
            *limit_lines = if id == "logs.more" { limit_lines.saturating_add(PAGE_LINES) } else { PAGE_LINES };
        }
        return Ok(Some(json!({ "ok": true })));
    }
    if id == "logs.open_folder" {
        let dir = svc.rt.block_on(api::logs_folder(game_id)).map_err(|e| rpc_err(&e))?;
        api::open_folder(&dir).map_err(|e| rpc_err(&e))?;
        return Ok(Some(json!({ "ok": true })));
    }
    if id == "logs.clear" {
        svc.rt.block_on(api::clear_game_logs(game_id)).map_err(|e| rpc_err(&e))?;
        svc.state.note = Some(t.pick("Logs removidos.", "Logs cleared.").into());
        return Ok(Some(json!({ "ok": true })));
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_beginning_of_a_long_log_is_left_out() {
        let log = (1..=2500).map(|n| format!("line {n}\n")).collect::<String>();
        let shown = tail(&log, 1000, LOG_TEXT_BYTES);
        assert!(shown.more && !shown.oversized);
        assert_eq!((shown.text.lines().next(), shown.text.lines().last()), (Some("line 1501"), Some("line 2500")));
        assert_eq!(shown.text.lines().count(), 1000);

        let all = tail(&log, 2500, LOG_TEXT_BYTES);
        assert!(!all.more && !all.oversized);
        assert_eq!(all.text.lines().count(), 2500);

        // The size limit counts what the message really carries, in whole lines.
        let shown = tail(&log, 2500, 1100);
        assert!(!shown.more && shown.oversized);
        assert_eq!(shown.text.lines().next(), Some("line 2401"));
        assert!(serde_json::to_string(shown.text).unwrap().len() <= 1100 + 2);
        let escapes = "\u{1b}[0m \"quoted\"\t\n".repeat(400);
        let shown = tail(&escapes, 1000, 2000);
        assert!(shown.oversized && serde_json::to_string(shown.text).unwrap().len() <= 2000 + 2);

        let single = "é".repeat(100);
        assert_eq!(tail(&single, 1000, 21).text, "é".repeat(10));
        assert_eq!(tail("", 1000, 10).text, "");
        assert_eq!(tail("one\r\n", 1, 10).text, "one");
    }

    #[test]
    fn modification_marks_become_local_dates() {
        let dated = with_local_dates("--- a.log | modified_unix=1760000000 ---\nx modified_unix=0 | modified_unix=abc", true);
        assert!(dated.starts_with("--- a.log | ") && dated.contains("/10/2025, "), "{dated}");
        assert!(dated.ends_with(" ---\nx — | modified_unix=abc"));
        assert!(with_local_dates("modified_unix=1760000000", false).ends_with('M'));
    }
}
