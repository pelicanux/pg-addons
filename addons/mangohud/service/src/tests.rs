use crate::{Service, editor::EditorTab, profile};
use peligames_addon_kit::native_ui::{self as ui, Context, Control, View};
use peligames_desktop::{DesktopServices, monitoring};
use std::path::PathBuf;

struct Profile(PathBuf);
impl Profile {
    fn new(name: &str) -> Self {
        let root = std::env::temp_dir().join(format!("mangohud-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        Self(root)
    }
    /// What the add-on finds when it starts: only what is on disk.
    fn open(&self) -> (Service, DesktopServices) {
        let desktop = DesktopServices::open(self.0.join("home/.config/PeliGames")).unwrap();
        (Service::default(), desktop)
    }
}
impl Drop for Profile {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn view(service: &Service, desktop: &DesktopServices, language: &str) -> View {
    let context = Context {
        language: language.into(),
        ..Default::default()
    };
    let view = service.view(desktop, &context).unwrap();
    ui::validate(&view).unwrap();
    view
}

fn columns(view: &View) -> (&[Control], &[Control]) {
    let controls = &view.categories[0].sections[0].controls;
    let split = controls.iter().find_map(|control| match control {
        Control::Split { left, right, .. } => Some((&left[..], &right[..])),
        _ => None,
    });
    split.expect("two columns")
}

fn options(column: &[Control]) -> &[Control] {
    match column.last() {
        Some(Control::ScrollList { items, .. }) => items,
        _ => panic!("a column ends in its options"),
    }
}

fn find<'a, T>(items: &'a [Control], pick: &impl Fn(&'a Control) -> Option<T>) -> Option<T> {
    items.iter().find_map(|control| {
        pick(control).or_else(|| match control {
            Control::Split { left, right, .. } => find(left, pick).or_else(|| find(right, pick)),
            Control::ScrollList { items, .. } => find(items, pick),
            Control::Inline { controls } | Control::SettingRow { controls, .. } => {
                find(controls, pick)
            }
            Control::PositionPreview {
                actions, footer, ..
            } => find(actions, pick).or_else(|| find(footer, pick)),
            _ => None,
        })
    })
}

fn preset(view: &View) -> &str {
    find(
        &view.categories[0].sections[0].controls,
        &|control| match control {
            Control::Select { id, value, .. } if id == "profile.select-preset" => {
                Some(value.as_str())
            }
            _ => None,
        },
    )
    .unwrap()
}

fn averages_on(view: &View) -> bool {
    find(
        &view.categories[0].sections[0].controls,
        &|control| match control {
            Control::TogglePill { id, selected, .. } if id == "metric.fps_metrics" => {
                Some(*selected)
            }
            _ => None,
        },
    )
    .unwrap()
}

fn previews_average(view: &View) -> bool {
    find(
        &view.categories[0].sections[0].controls,
        &|control| match control {
            Control::PositionPreview { frame, .. } => {
                Some(frame.lines.iter().any(|line| line.label == "AVG"))
            }
            _ => None,
        },
    )
    .unwrap()
}

fn stored(desktop: &DesktopServices, name: &str) -> monitoring::Settings {
    let presets = desktop.monitoring_presets().unwrap();
    presets
        .into_iter()
        .find(|preset| preset.name == name)
        .unwrap()
        .settings
}

/// "Médias" shows the averages, "Simples" does not and is the one in use.
fn with_two_presets(name: &str) -> (Profile, Service, DesktopServices) {
    let root = Profile::new(name);
    let (mut service, desktop) = root.open();
    for (value, name) in [("avg", "Médias"), ("", "Simples")] {
        profile::save(&mut service, &desktop, "profile.select-preset", "").unwrap();
        profile::save(&mut service, &desktop, "field.fps_metrics", value).unwrap();
        profile::save(&mut service, &desktop, "profile.save", name).unwrap();
    }
    (root, service, desktop)
}

#[test]
fn choosing_a_preset_fills_the_screen_and_it_stays_chosen_after_a_restart() {
    let (root, mut service, desktop) = with_two_presets("choose");
    let shown = view(&service, &desktop, "pt-BR");
    assert_eq!(preset(&shown), "Simples");
    assert!(!averages_on(&shown) && !previews_average(&shown));

    profile::save(&mut service, &desktop, "profile.select-preset", "Médias").unwrap();
    let shown = view(&service, &desktop, "pt-BR");
    assert_eq!(preset(&shown), "Médias");
    assert!(averages_on(&shown) && previews_average(&shown));

    let (service, desktop) = root.open();
    let shown = view(&service, &desktop, "en");
    assert_eq!(preset(&shown), "Médias");
    assert!(averages_on(&shown));
}

#[test]
fn a_change_is_saved_in_the_chosen_preset_only() {
    let (_root, mut service, desktop) = with_two_presets("change");
    profile::save(&mut service, &desktop, "profile.select-preset", "Médias").unwrap();
    profile::save(&mut service, &desktop, "metric.battery", "true").unwrap();
    assert_eq!(stored(&desktop, "Médias")["battery"], true);
    assert_eq!(stored(&desktop, "Simples")["battery"], false);
    assert_eq!(
        desktop.monitoring_profile().unwrap().settings["battery"],
        true
    );

    // Without a preset, only the profile in use changes.
    profile::save(&mut service, &desktop, "profile.select-preset", "").unwrap();
    assert_eq!(preset(&view(&service, &desktop, "pt-BR")), "");
    assert_eq!(
        desktop.monitoring_profile().unwrap().settings["battery"],
        true
    );
    profile::save(&mut service, &desktop, "metric.battery", "false").unwrap();
    assert_eq!(stored(&desktop, "Médias")["battery"], true);
    assert_eq!(
        desktop.monitoring_profile().unwrap().settings["battery"],
        false
    );
}

#[test]
fn deleting_or_missing_presets_keep_the_profile_in_use() {
    let (root, mut service, desktop) = with_two_presets("missing");
    profile::save(&mut service, &desktop, "profile.select-preset", "Médias").unwrap();
    let in_use = desktop.monitoring_profile().unwrap().settings;
    assert!(profile::save(&mut service, &desktop, "profile.select-preset", "Ausente").is_err());
    assert_eq!(preset(&view(&service, &desktop, "pt-BR")), "Médias");

    profile::save(&mut service, &desktop, "profile.remove", "").unwrap();
    assert_eq!(desktop.monitoring_presets().unwrap().len(), 1);
    assert_eq!(preset(&view(&service, &desktop, "pt-BR")), "");
    assert_eq!(desktop.monitoring_profile().unwrap().settings, in_use);
    // Nothing is chosen, so there is nothing to delete.
    profile::save(&mut service, &desktop, "profile.remove", "").unwrap();
    assert_eq!(desktop.monitoring_presets().unwrap().len(), 1);

    profile::save(&mut service, &desktop, "profile.select-preset", "Simples").unwrap();
    let file = desktop
        .monitoring_directory()
        .unwrap()
        .join("custom-presets.json");
    std::fs::remove_file(file).unwrap();
    let (mut service, desktop) = root.open();
    assert_eq!(preset(&view(&service, &desktop, "pt-BR")), "");
    profile::save(&mut service, &desktop, "metric.battery", "true").unwrap();
    assert!(desktop.monitoring_presets().unwrap().is_empty());
}

#[test]
fn a_style_and_the_global_reset_leave_the_preset_as_it_was() {
    let (_root, mut service, desktop) = with_two_presets("style");
    for (action, value) in [("profile.style", "full"), ("profile.reset", "")] {
        profile::save(&mut service, &desktop, "profile.select-preset", "Médias").unwrap();
        let before = stored(&desktop, "Médias");
        profile::save(&mut service, &desktop, action, value).unwrap();
        assert_eq!(preset(&view(&service, &desktop, "pt-BR")), "", "{action}");
        assert_eq!(stored(&desktop, "Médias"), before, "{action}");
    }
    // The appearance is a change like any other, and the button asks first.
    profile::save(&mut service, &desktop, "profile.select-preset", "Médias").unwrap();
    profile::save(&mut service, &desktop, "field.gpu_color", "112233").unwrap();
    let shown = view(&service, &desktop, "pt-BR");
    let question = find(
        &shown.categories[0].sections[0].controls,
        &|control| match control {
            Control::Button {
                id, confirmation, ..
            } if id == "profile.reset-appearance" => confirmation.clone(),
            _ => None,
        },
    );
    assert!(question.is_some_and(|text| text.contains("Médias")));
    profile::save(&mut service, &desktop, "profile.reset-appearance", "").unwrap();
    assert_eq!(preset(&view(&service, &desktop, "pt-BR")), "Médias");
    assert_eq!(
        stored(&desktop, "Médias")["gpu_color"],
        monitoring::defaults()["gpu_color"]
    );
}

#[test]
fn both_tabs_have_two_columns_and_every_option() {
    let root = Profile::new("columns");
    let (mut service, desktop) = root.open();
    let shown = view(&service, &desktop, "pt-BR");
    let (left, right) = columns(&shown);
    assert!(matches!(right[0], Control::PositionPreview { .. }));
    assert!(options(left).len() > 5 && options(right).len() > 5);

    service.hub_tab = EditorTab::Advanced;
    let shown = view(&service, &desktop, "en");
    let (left, right) = columns(&shown);
    assert!(matches!(right[0], Control::PositionPreview { .. }));
    let (left, right) = (options(left), options(right));
    assert!(
        left.len().abs_diff(right.len()) < 10,
        "{} and {}",
        left.len(),
        right.len()
    );
    for spec in monitoring::specs() {
        // "Monitored GPU" replaces it.
        if spec.key == "gpu_list" {
            continue;
        }
        let ids = [
            format!("field.{}", spec.key),
            format!("config.{}", spec.key),
        ];
        let has = |id: &String| ids.contains(id);
        let found = find(&[left, right].concat(), &|control| match control {
            Control::Select { id, .. }
            | Control::Switch { id, .. }
            | Control::KeyBinding { id, .. }
            | Control::ColorField { id, .. }
            | Control::NumberField { id, .. }
            | Control::PlainField { id, .. } => has(id).then_some(()),
            _ => None,
        });
        assert!(found.is_some(), "{} is missing", spec.key);
    }
}

#[test]
fn search_results_stay_beside_the_field() {
    let root = Profile::new("search");
    let (mut service, desktop) = root.open();
    service.hub_tab = EditorTab::Advanced;
    let found = |column: &[Control]| {
        options(column)
            .iter()
            .any(|c| matches!(c, Control::SettingsHeading { accent: true, .. }))
    };
    for (search, expected) in [
        ("arredondamento", (true, false)),
        ("temperatura", (true, true)),
        ("zzz", (false, false)),
    ] {
        profile::save(&mut service, &desktop, "profile.search", search).unwrap();
        let shown = view(&service, &desktop, "pt-BR");
        let (left, right) = columns(&shown);
        assert_eq!((found(left), found(right)), expected, "{search}");
    }
}
