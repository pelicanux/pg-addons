//! Red Dead Redemption 2 packages without an `install.xml`: folders shared by
//! every Lenny's Mod Loader mod, loose streaming assets and scripts, as the
//! Vortex extension places them.

/// Folders LML reads directly from `lml`.
const SHARED: [&str; 2] = ["stream", "replace"];
/// Game archives that LML replacements mirror (`update_4/x64/...`).
const ARCHIVES: [&str; 5] = ["update", "update_1", "update_2", "update_3", "update_4"];
/// Assets LML streams by file name.
const STREAMED: [&str; 7] = [".ytd", ".ydd", ".yft", ".ydr", ".ymt", ".ybn", ".ycd"];
/// Scripts ScriptHookRDR2 .NET compiles itself.
const SCRIPTS: [&str; 2] = [".cs", ".vb"];

fn ends(path: &str, extensions: &[&str]) -> bool {
    let path = path.to_ascii_lowercase();
    extensions.iter().any(|extension| path.ends_with(extension))
}
/// Path from the first of `folders` on, wrapper folders removed.
fn from_folder<'a>(path: &'a str, folders: &[&str]) -> Option<&'a str> {
    let mut start = 0;
    for part in path.split('/') {
        let end = start + part.len();
        if end == path.len() { return None; }
        if folders.iter().any(|folder| part.eq_ignore_ascii_case(folder)) { return Some(&path[start..]); }
        start = end + 1;
    }
    None
}

/// Destination of a file no route of the module placed, or none when unknown.
pub(super) fn target(source: &str, entries: &[String]) -> Option<String> {
    if entries.iter().any(|entry| ends(entry, &["install.xml", "fomod/moduleconfig.xml"])) { return None; }
    if let Some(path) = from_folder(source, &SHARED) {
        let (folder, rest) = path.split_once('/')?;
        return Some(format!("lml/{}/{rest}", folder.to_ascii_lowercase()));
    }
    let mirrored = |path: &str| from_folder(path, &ARCHIVES).filter(|path| path.split('/').nth(1).is_some_and(|part| part.eq_ignore_ascii_case("x64"))).map(str::to_string);
    if let Some(path) = mirrored(source) { return Some(format!("lml/replace/{path}")); }
    let name = source.rsplit('/').next().unwrap_or(source);
    // Loose assets only when nothing in the package says where they belong.
    let placed = entries.iter().any(|entry| from_folder(entry, &SHARED).is_some() || mirrored(entry).is_some());
    if ends(source, &STREAMED) && !placed { return Some(format!("lml/stream/{name}")); }
    let tool = entries.iter().any(|entry| ends(entry, &[".exe"]) || ends(entry, &STREAMED));
    (ends(source, &SCRIPTS) && !tool).then(|| format!("scripts/{name}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plan(entries: &[&str]) -> Vec<Option<String>> {
        let entries: Vec<String> = entries.iter().map(|entry| entry.to_string()).collect();
        entries.iter().map(|entry| target(entry, &entries)).collect()
    }
    fn some(targets: &[&str]) -> Vec<Option<String>> { targets.iter().map(|target| (!target.is_empty()).then(|| target.to_string())).collect() }

    #[test]
    fn shared_folders_and_loose_assets_go_to_lml() {
        assert_eq!(plan(&["Horse/Stream/horse.ytd", "Horse/readme.txt"]), some(&["lml/stream/horse.ytd", ""]));
        assert_eq!(plan(&["replace/update_4/x64/a.meta"]), some(&["lml/replace/update_4/x64/a.meta"]));
        assert_eq!(plan(&["Fix/update_4/x64/a.meta", "Fix/update_4/a.txt"]), some(&["lml/replace/update_4/x64/a.meta", ""]));
        assert_eq!(plan(&["Horse/horse.ytd", "Horse/horse.ydd"]), some(&["lml/stream/horse.ytd", "lml/stream/horse.ydd"]));
    }
    #[test]
    fn scripts_go_to_scripts_and_packages_with_an_installer_are_left_alone() {
        assert_eq!(plan(&["Bounty/Bounty.cs"]), some(&["scripts/Bounty.cs"]));
        assert_eq!(plan(&["Tool/Tool.exe", "Tool/source.cs"]), some(&["", ""]));
        assert_eq!(plan(&["Example/install.xml", "Example/stream/model.ytd"]), some(&["", ""]));
    }
}
