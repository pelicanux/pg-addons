//! Settings files without sections, as ANR and nr-record write them. `OptiScaler.ini`, which has
//! sections, uses the editor shared by the integrations.
use std::collections::BTreeMap;

pub fn parse(text: &str) -> BTreeMap<String, String> {
    text.lines()
        .filter_map(entry)
        .map(|(key, value)| (key.into(), value.into()))
        .collect()
}

fn entry(line: &str) -> Option<(&str, &str)> {
    let line = line.trim();
    if line.starts_with([';', '#', '[']) {
        return None;
    }
    let (key, value) = line.split_once('=')?;
    Some((key.trim(), value.trim()))
}

/// Changes one key, or adds it, and keeps everything else as it was.
pub fn put(text: &str, key: &str, value: &str) -> String {
    let newline = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let setting = format!("{key} = {value}");
    let mut found = false;
    let mut lines: Vec<_> = text
        .lines()
        .map(|line| match entry(line) {
            Some((name, _)) if name == key => {
                found = true;
                setting.as_str()
            }
            _ => line,
        })
        .collect();
    if !found {
        lines.push(&setting);
    }
    lines.join(newline) + newline
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_key_changes_and_the_rest_of_the_file_stays() {
        let source = "; scene_cut = 9\r\nscene_cut = 1\r\npath = auto\r\n";
        let changed = put(source, "scene_cut", "0");
        assert_eq!(
            changed,
            "; scene_cut = 9\r\nscene_cut = 0\r\npath = auto\r\n"
        );
        assert_eq!(parse(&changed)["scene_cut"], "0");
        assert_eq!(put("a = 1\n", "forward", ""), "a = 1\nforward = \n");
        assert_eq!(parse("forward =\n")["forward"], "");
    }
}
