//! Texts of the interface catalogs, including errors and the phases of a download.
use peligames_mako::Failure;
use std::{collections::BTreeMap, sync::OnceLock};

type Catalog = BTreeMap<String, String>;

/// Texts of one language. Lives as long as the service, as the progress of a job requires.
#[derive(Clone, Copy)]
pub(crate) struct Text(&'static Catalog);

impl Text {
    pub(crate) fn new(language: &str) -> Self {
        static PORTUGUESE: OnceLock<Catalog> = OnceLock::new();
        static ENGLISH: OnceLock<Catalog> = OnceLock::new();
        let load = |source| serde_json::from_str(source).expect("bundled MAKO translations");
        Self(if language.starts_with("pt") {
            PORTUGUESE.get_or_init(|| load(include_str!("../../../ui/locales/pt-BR.json")))
        } else {
            ENGLISH.get_or_init(|| load(include_str!("../../../ui/locales/en.json")))
        })
    }

    /// The language of the session, for errors outside a request of the interface.
    pub(crate) fn system() -> Self {
        let language = ["LC_ALL", "LC_MESSAGES", "LANG"]
            .into_iter()
            .filter_map(|name| std::env::var(name).ok())
            .find(|value| !value.is_empty());
        Self::new(&language.unwrap_or_default())
    }

    pub(super) fn get(self, key: &'static str) -> &'static str {
        let found = self.0.get(key).map(String::as_str);
        debug_assert!(found.is_some(), "missing MAKO text: {key}");
        found.unwrap_or(key)
    }

    pub(super) fn with(self, key: &'static str, name: &str, value: &str) -> String {
        self.get(key).replace(&format!("{{{name}}}"), value)
    }

    /// What went wrong and what to do. Errors without a code keep their technical detail.
    pub(crate) fn explain(self, error: &str) -> String {
        match Failure::parse(error) {
            Some(failure) => self.get(failure.code()).into(),
            None => self.with("failure.other", "detail", error),
        }
    }

    pub(super) fn phase(self, phase: &str) -> &'static str {
        self.get(match phase {
            "connecting" => "phase.connecting",
            "downloading" => "phase.downloading",
            "verifying" => "phase.verifying",
            _ => "phase.installing",
        })
    }
}
