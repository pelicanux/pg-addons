//! Name and version shown for an installed mod. The library keeps the original values.
use crate::commands::nexus_local::LocalMod;

/// The site's own name wins; downloaded file names are only a visual fallback.
pub(super) fn label(item: &LocalMod) -> (String, String) {
    let source = item.nexus_source.as_ref();
    let known = |parsed: &str| {
        [item.version.as_str(), source.map_or("", |source| source.version.as_str()), parsed]
            .into_iter()
            .find(|version| !version.is_empty())
            .unwrap_or_default()
            .to_owned()
    };
    if let Some(name) = source.map(|source| source.name.trim()).filter(|name| !name.is_empty()) {
        return (name.to_owned(), known(""));
    }
    let parsed = download_name(&item.name).or_else(|| trailing_version(&item.name).filter(|_| source.is_none()));
    let (name, version) = parsed.unwrap_or((&item.name, ""));
    let name = name.replace('_', " ").split_whitespace().collect::<Vec<_>>().join(" ");
    (name, known(&version.replace('-', ".")))
}

/// Still lacking the name or version that the site or the package can supply.
pub(super) fn incomplete(item: &LocalMod) -> bool {
    item.version.is_empty() || item.nexus_source.as_ref().is_some_and(|source| source.name.is_empty())
}

fn digits(text: &str) -> usize {
    text.bytes().take_while(u8::is_ascii_digit).count()
}

fn after_separator(text: &str) -> Option<&str> {
    text.strip_prefix([' ', '-'])
}

/// `Name-<mod id>-<version>-<upload time>`, as the site names its files.
fn download_name(name: &str) -> Option<(&str, &str)> {
    name.match_indices([' ', '-']).find_map(|(end, _)| {
        let rest = &name[end + 1..];
        let id = digits(rest);
        let rest = after_separator(&rest[id..]).filter(|_| id > 0)?;
        // A version may look like it continues into the time: the longest one that still has a time after it.
        let mut length = digits(rest);
        let mut version = None;
        while length > 0 {
            let Some(more) = rest[length..].strip_prefix(['.', '-']).map(digits).filter(|more| *more > 0) else { break };
            length += 1 + more;
            if after_separator(&rest[length..]).is_some_and(is_upload_time) {
                version = Some(&rest[..length]);
            }
        }
        version.map(|version| (&name[..end], version))
    })
}

fn is_upload_time(text: &str) -> bool {
    let iso = || {
        text.len() >= 11
            && text.bytes().take(11).enumerate().all(|(index, byte)| match index {
                4 | 7 => byte == b'-',
                10 => byte == b'T',
                _ => byte.is_ascii_digit(),
            })
    };
    digits(text) >= 9 || iso()
}

/// `Name-1.2.3`, common in packages from outside the site.
fn trailing_version(name: &str) -> Option<(&str, &str)> {
    name.match_indices('-').map(|(end, _)| (&name[..end], &name[end + 1..])).find(|(_, version)| {
        version.contains('.') && version.split('.').all(|part| !part.is_empty() && digits(part) == part.len())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn shown(name: &str, version: &str, source: Option<(&str, &str)>) -> (String, String) {
        let mut item = json!({"id": "a", "name": name, "version": version, "archive": "a.zip", "size": 1});
        if let Some((name, version)) = source {
            item["nexus_source"] = json!({"domain": "valheim", "mod_id": 1, "file_id": 2, "name": name, "version": version,
                "requirements": {"items": [], "complete": true, "error": null}});
        }
        label(&serde_json::from_value(item).unwrap())
    }

    #[test]
    fn names_are_readable_and_official_data_wins() {
        for (name, version, source, expected) in [
            ("Raw_name-12-1-0-1700000000", "", Some((" Better UI ", "2.1")), ("Better UI", "2.1")),
            ("x", "3.0", Some(("Better UI", "2.1")), ("Better UI", "3.0")),
            ("Sky_UI  SE-12604-5-2-1700000000", "", None, ("Sky UI SE", "5.2")),
            ("Sky UI 12604 5.2.1 2024-01-31T10-00", "", None, ("Sky UI", "5.2.1")),
            ("Mod-2-Thing-77-1-0-4-1700000000 (1)", "", None, ("Mod-2-Thing", "1.0.4")),
            ("BepInExPack-5.4.23", "", None, ("BepInExPack", "5.4.23")),
            ("BepInExPack-5.4.23", "9", None, ("BepInExPack", "9")),
            // Known to come from the site: a version is not guessed from a short name.
            ("BepInExPack-5.4.23", "", Some(("", "")), ("BepInExPack-5.4.23", "")),
            ("Plain_mod", "", None, ("Plain mod", "")),
            ("Área-1", "", None, ("Área-1", "")),
        ] {
            let (name, version) = shown(name, version, source);
            assert_eq!((name.as_str(), version.as_str()), expected);
        }
    }
}
