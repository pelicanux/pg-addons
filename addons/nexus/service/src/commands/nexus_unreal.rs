//! Unreal family: rules of the Vortex Unreal template that need the whole
//! package, not just one file (plugin mods, LogicMods and pak companions).
use super::nexus_modules::{Definition, Family};

fn name(path: &str) -> &str { path.rsplit('/').next().unwrap_or(path) }
fn has_extension(path: &str, extension: &str) -> bool { path.to_ascii_lowercase().ends_with(&extension.to_ascii_lowercase()) }
/// The path goes through a folder with this name (the file itself does not count).
fn inside(path: &str, folder: &str) -> bool {
    path.rsplit_once('/').is_some_and(|(parent, _)| parent.split('/').any(|part| part.eq_ignore_ascii_case(folder)))
}

/// Plugin mods: the folder holding a `.uplugin` goes whole to the plugin folder,
/// named after the plugin (`Mods/<Name>/` for `Name.uplugin`).
pub(super) fn plugin_mod(module: &Definition, source: &str, entries: &[String]) -> Option<String> {
    let Some(Family::Unreal { project, plugin_mods: Some(folder), .. }) = &module.family else { return None };
    let plugins = entries.iter().filter(|entry| has_extension(entry, ".uplugin")).map(|entry| match entry.rsplit_once('/') {
        Some((parent, file)) => (format!("{parent}/"), file),
        None => (String::new(), entry.as_str()),
    });
    let (root, file) = plugins.filter(|(root, file)| file.len() > ".uplugin".len() && source.starts_with(root.as_str())).max_by_key(|(root, _)| root.len())?;
    Some(format!("{project}/{folder}/{}/{}", &file[..file.len() - ".uplugin".len()], &source[root.len()..]))
}

/// Blueprint paks: UE4SS loads only those directly in `LogicMods`, so the template
/// drops the subfolders and keeps the first of two equal names. Folders stay when
/// the package describes the game layout (`Binaries` beside `Content`), brings paks
/// for other folders or has an installer of its own.
/// `None`: `target` stands; `Some(None)`: the file is left out.
pub(super) fn logic_mod(module: &Definition, source: &str, target: &str, entries: &[String]) -> Option<Option<String>> {
    if !matches!(module.family, Some(Family::Unreal { logic_folders: false, .. })) { return None; }
    let folder = format!("{}/", module.ue4ss()?.logic_mods);
    target.strip_prefix(&folder)?;
    let file = name(source);
    // `config.lua` is read by UE4SS from the mod's own folder.
    if file.eq_ignore_ascii_case("config.lua") || module.routes_below(&folder, target) { return None; }
    let files = || entries.iter().filter(|entry| !entry.ends_with('/'));
    let game_layout = files().any(|entry| inside(entry, "Binaries")) && files().any(|entry| inside(entry, "Content"));
    if game_layout || files().any(|entry| has_extension(entry, ".pak") && !inside(entry, "LogicMods") || has_extension(entry, "fomod/ModuleConfig.xml")) { return None; }
    let first = files().find(|entry| inside(entry, "LogicMods") && name(entry).eq_ignore_ascii_case(file));
    Some(first.is_none_or(|first| first == source).then(|| format!("{folder}{file}")))
}

/// Files a game reads beside its paks (`.json`, `.toml`, `.sig`), in packages
/// that bring paks and no script mod.
pub(super) fn pak_companion(module: &Definition, source: &str, entries: &[String]) -> Option<String> {
    let Some(Family::Unreal { project, pak_extras, .. }) = &module.family else { return None };
    let ends = |suffix: &str| entries.iter().any(|entry| has_extension(entry, suffix));
    (pak_extras.iter().any(|extension| has_extension(source, extension)) && ends(".pak") && !ends("Scripts/main.lua") && !ends("dlls/main.dll"))
        .then(|| format!("{project}/Content/Paks/~mods/{}", name(source)))
}

#[cfg(test)]
mod tests {
    use super::*;
    const ID: &str = "00000000-0000-4000-8000-000000000001";

    fn module(family: &str, routes: &str) -> Definition {
        let json = format!(r#"{{"schema":1,"version":"1.0.0","domain":"unrealtest","name":"Unreal Test","platform":"proton","engine":"deployment",
            "family":{{"kind":"unreal","project":"Game"{family}}},"executable":"Game.exe","required":["Game.exe"],
            "header":[77,90],"destinations":[],"routes":[{routes}]}}"#);
        super::super::nexus_modules::parse(json.as_bytes()).unwrap()
    }
    fn plan(module: &Definition, entries: &[&str]) -> Vec<Option<String>> {
        let entries: Vec<String> = entries.iter().map(|entry| entry.to_string()).collect();
        entries.iter().map(|entry| module.route_package(entry, ID, &entries).unwrap()).collect()
    }
    fn some(targets: &[&str]) -> Vec<Option<String>> { targets.iter().map(|target| (!target.is_empty()).then(|| target.to_string())).collect() }

    #[test]
    fn blueprint_paks_go_directly_into_logic_mods() {
        let game = module("", "");
        assert_eq!(plan(&game, &["Pack/LogicMods/Menu/Menu.pak", "Pack/LogicMods/Menu/Menu.utoc", "Pack/LogicMods/Old/Menu.pak", "Pack/LogicMods/Menu/config.lua", "Pack/readme.txt"]),
            some(&["Game/Content/Paks/LogicMods/Menu.pak", "Game/Content/Paks/LogicMods/Menu.utoc", "", "Game/Content/Paks/LogicMods/Menu/config.lua", ""]));
        // A path of the game itself is no reason to keep the subfolder.
        assert_eq!(plan(&game, &["Game/Content/Paks/LogicMods/Menu/Menu.pak"]), some(&["Game/Content/Paks/LogicMods/Menu.pak"]));
    }
    #[test]
    fn logic_mods_keep_their_folders_when_the_package_has_a_layout() {
        let game = module("", "");
        let kept = "Game/Content/Paks/LogicMods/Menu/Menu.pak";
        assert_eq!(plan(&game, &["Game/Content/Paks/LogicMods/Menu/Menu.pak", "Game/Binaries/Win64/ue4ss/Mods/Menu/Scripts/main.lua"])[0].as_deref(), Some(kept));
        assert_eq!(plan(&game, &["LogicMods/Menu/Menu.pak", "~mods/Skin.pak"]), some(&[kept, "Game/Content/Paks/~mods/Skin.pak"]));
        assert_eq!(plan(&module(r#","logic_folders":true"#, ""), &["LogicMods/Menu/Menu.pak"])[0].as_deref(), Some(kept));
        // A folder the module names itself stays whole.
        let own = module("", r#"{"kind":"prefix","source":"Tool/","target":"Game/Content/Paks/LogicMods/Tool/","search":true}"#);
        assert_eq!(plan(&own, &["Tool/audio/a.wav", "LogicMods/Tool/Tool.pak"]), some(&["Game/Content/Paks/LogicMods/Tool/audio/a.wav", "Game/Content/Paks/LogicMods/Tool/Tool.pak"]));
    }
    #[test]
    fn pak_companions_follow_the_paks_but_not_script_mods() {
        let game = module(r#","pak_extras":[".json"]"#, "");
        assert_eq!(plan(&game, &["Song/Song.pak", "Song/Song.json"]), some(&["Game/Content/Paks/~mods/Song.pak", "Game/Content/Paks/~mods/Song.json"]));
        assert_eq!(plan(&game, &["Song.json"]), some(&[""]));
        assert_eq!(plan(&game, &["Song.pak", "Song.json", "Menu/Scripts/main.lua"])[1], None);
        assert_eq!(plan(&module("", ""), &["Song.pak", "Song.json"])[1], None);
        assert!(super::super::nexus_modules::parse(br#"{"schema":1,"version":"1.0.0","domain":"unrealtest","name":"U","platform":"proton","engine":"deployment",
            "family":{"kind":"unreal","project":"Game","pak_extras":[".exe"]},"executable":"Game.exe","required":["Game.exe"],"header":[77,90],"destinations":[],"routes":[]}"#).is_err());
    }
}
