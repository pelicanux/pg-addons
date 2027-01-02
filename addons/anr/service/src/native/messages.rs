//! The bundled translations, and failures told with what to do next.
use crate::{download::Progress, failure::Failure};
use peligames_addon_kit::protocol::TransferProgress;
use std::{
    collections::BTreeMap,
    sync::{Arc, LazyLock},
};

#[derive(Clone, Copy)]
pub(super) struct Text(&'static str, &'static BTreeMap<String, String>);

impl Text {
    pub(super) fn new(language: &str) -> Self {
        fn catalog(source: &str) -> BTreeMap<String, String> {
            serde_json::from_str(source).expect("bundled ANR translations")
        }
        static PORTUGUESE: LazyLock<BTreeMap<String, String>> =
            LazyLock::new(|| catalog(include_str!("../../../ui/locales/pt-BR.json")));
        static ENGLISH: LazyLock<BTreeMap<String, String>> =
            LazyLock::new(|| catalog(include_str!("../../../ui/locales/en.json")));
        if language.starts_with("pt") {
            Self("pt-BR", &PORTUGUESE)
        } else {
            Self("en", &ENGLISH)
        }
    }

    pub(super) fn language(self) -> &'static str {
        self.0
    }

    pub(super) fn get(self, key: &'static str) -> &'static str {
        debug_assert!(self.1.contains_key(key), "missing ANR text: {key}");
        self.1.get(key).map_or(key, String::as_str)
    }

    /// The text of `key` with `{name}` replaced by `value`.
    pub(super) fn with(self, key: &'static str, name: &str, value: &str) -> String {
        self.get(key).replace(&format!("{{{name}}}"), value)
    }
}

/// File problems that deserve their own explanation, by what the system or the kit says.
const KNOWN: [(&str, &str); 6] = [
    ("being changed by another process", "error_lock"),
    // ENOSPC and EDQUOT, then EACCES, EPERM and EROFS.
    ("(os error 28)", "error_space"),
    ("(os error 122)", "error_space"),
    ("(os error 13)", "error_permission"),
    ("(os error 1)", "error_permission"),
    ("(os error 30)", "error_permission"),
];

pub(super) fn explain(t: Text, failure: &Failure) -> String {
    let key = match failure {
        Failure::MissingAnr => "error_missing_anr",
        Failure::OlderAnr => "error_older_anr",
        Failure::MissingRecorder => "error_missing_recorder",
        Failure::MissingViewer => "error_missing_viewer",
        Failure::MissingOptiScaler => "error_missing_optiscaler",
        Failure::NotInstalled => "error_not_installed",
        Failure::LinuxGame => "linux_text",
        Failure::UnknownFolder => "folder_text",
        Failure::GameRunning => "running",
        Failure::Busy => "error_busy",
        Failure::Value => "error_value",
        Failure::NoRelease => "error_no_release",
        Failure::Network(detail) => return t.with("error_network", "detail", detail),
        Failure::Package(detail) => return t.with("error_package", "detail", detail),
        Failure::Files(detail) => {
            let known = KNOWN.iter().find(|(message, _)| detail.contains(message));
            match known {
                Some((_, key)) => key,
                None => return t.with("error_files", "detail", detail),
            }
        }
    };
    t.get(key).into()
}

/// The launcher shows the phase as it comes.
pub(super) fn translated(t: Text, progress: Progress) -> Progress {
    Arc::new(move |step| {
        let phase = match step.phase {
            "checking" => "phase_checking",
            "connecting" => "phase_connecting",
            "downloading" => "phase_downloading",
            _ => "phase_extracting",
        };
        progress(TransferProgress {
            phase: t.get(phase),
            ..step
        })
    })
}
