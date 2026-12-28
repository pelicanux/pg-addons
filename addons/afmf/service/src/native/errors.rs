//! Failures of the component told in the person's language, with what to do next.
use super::{error, RpcError, Text};

/// Messages with their own explanation, from this integration's core and from the shared kit.
const KNOWN: [(&str, &str); 10] = [
    ("An Add-on operation is already running", "error_busy"),
    ("Wait for the current Add-on operation", "error_busy"),
    ("Close games using this component", "error_in_use"),
    ("package integrity verification failed", "error_package"),
    // The package is the official one, but not what this integration knows how to use.
    ("Runtime do AFMF incompleto", "error_contents"),
    ("A biblioteca do AFMF não é", "error_contents"),
    ("Manifesto do AFMF", "error_contents"),
    ("Unsupported AFMF", "error_version"),
    // ENOSPC and EDQUOT, as the standard library writes them.
    ("(os error 28)", "error_space"),
    ("(os error 122)", "error_space"),
];

/// `fallback` explains the step that failed; its `{detail}`, if any, receives the original message.
pub(super) fn text(t: Text, fallback: &'static str, detail: &str) -> String {
    KNOWN
        .iter()
        .find(|(message, _)| detail.contains(message))
        .map_or_else(
            || t.with(fallback, "detail", detail),
            |(_, key)| t.get(key).into(),
        )
}

pub(super) fn explain(t: Text, fallback: &'static str, detail: &str) -> RpcError {
    error(text(t, fallback, detail))
}
