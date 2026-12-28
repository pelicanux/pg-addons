//! Interface language: every visible sentence comes from the add-on's catalogs.
use std::{collections::BTreeMap, sync::LazyLock};

const PT_BR: &str = include_str!("../../../ui/locales/pt-BR.json");
const EN: &str = include_str!("../../../ui/locales/en.json");

type Catalog = BTreeMap<String, String>;

#[derive(Clone, Copy)]
pub(super) struct Text(&'static str, &'static Catalog);

impl Text {
    pub(super) fn new(language: &str) -> Self {
        fn read(source: &str) -> Catalog {
            serde_json::from_str(source).expect("bundled recorder translations")
        }
        static PORTUGUESE: LazyLock<Catalog> = LazyLock::new(|| read(PT_BR));
        static ENGLISH: LazyLock<Catalog> = LazyLock::new(|| read(EN));
        if language.starts_with("pt") {
            Self("pt-BR", &PORTUGUESE)
        } else {
            Self("en", &ENGLISH)
        }
    }

    pub(super) fn language(&self) -> &'static str {
        self.0
    }

    pub(super) fn get(&self, key: &str) -> String {
        debug_assert!(self.1.contains_key(key), "missing translation: {key}");
        self.1.get(key).cloned().unwrap_or_else(|| key.into())
    }

    /// For the progress of a job, which outlives the request.
    pub(super) fn lasting(&self, key: &'static str) -> &'static str {
        self.1.get(key).map_or(key, String::as_str)
    }

    /// Replaces `{name}` with the given value.
    pub(super) fn with(&self, key: &str, values: &[(&str, &str)]) -> String {
        values.iter().fold(self.get(key), |text, (name, value)| {
            text.replace(&format!("{{{name}}}"), value)
        })
    }

    pub(super) fn duration(&self, seconds: u64) -> String {
        let part = |key: &str, value: u64| self.with(key, &[("value", &value.to_string())]);
        let (hours, minutes, rest) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
        let mut parts = Vec::new();
        if hours > 0 {
            parts.push(part("unit_hours", hours));
        }
        if minutes > 0 {
            parts.push(part("unit_minutes", minutes));
        }
        if hours == 0 && (rest > 0 || parts.is_empty()) {
            parts.push(part("unit_seconds", rest));
        }
        parts.join(" ")
    }

    pub(super) fn size(&self, bytes: u64) -> String {
        const MB: f64 = 1024. * 1024.;
        let megabytes = bytes as f64 / MB;
        let (key, value) = if megabytes >= 1024. {
            ("unit_gb", megabytes / 1024.)
        } else {
            ("unit_mb", megabytes)
        };
        let value = format!("{value:.1}").replace('.', &self.get("decimal_separator"));
        self.with(key, &[("value", &value)])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn placeholders(text: &str) -> Vec<&str> {
        let mut names: Vec<_> = text
            .split('{')
            .skip(1)
            .filter_map(|rest| rest.split_once('}').map(|(name, _)| name))
            .collect();
        names.sort_unstable();
        names
    }

    #[test]
    fn both_languages_have_the_same_keys_and_placeholders() {
        let (pt, en) = (Text::new("pt-BR"), Text::new("en"));
        assert_eq!(
            pt.1.keys().collect::<Vec<_>>(),
            en.1.keys().collect::<Vec<_>>()
        );
        for (key, text) in pt.1 {
            assert!(
                !text.trim().is_empty() && !en.1[key].trim().is_empty(),
                "{key}"
            );
            assert_eq!(placeholders(text), placeholders(&en.1[key]), "{key}");
        }
    }

    #[test]
    fn durations_and_sizes_are_short() {
        let t = Text::new("pt-BR");
        assert_eq!(t.duration(0), "0 s");
        assert_eq!(t.duration(35), "35 s");
        assert_eq!(t.duration(120), "2 min");
        assert_eq!(t.duration(125), "2 min 5 s");
        assert_eq!(t.duration(3725), "1 h 2 min");
        assert_eq!(t.size(13_002_342), "12,4 MB");
        assert_eq!(Text::new("en").size(2 * 1024 * 1024 * 1024), "2.0 GB");
    }
}
