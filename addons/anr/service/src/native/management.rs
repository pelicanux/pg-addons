//! What is downloaded, shared by every game: ANR and the optional recorder.
use super::{
    Screen,
    controls::{note, section},
    downloads, record,
};
use crate::component::Package;
use peligames_addon_kit::{
    managed::Component,
    native_ui::{Control, Section},
};

pub(super) const ID: &str = "management";
pub(super) const VIEWER: &str = "management.viewer";

const LINKS: [(&str, &str); 2] = [
    ("project", "https://github.com/apex-compute/ANR"),
    ("site", "https://apexcompute.com/neural-rendering"),
];

pub(super) fn sections(screen: &Screen, in_game: bool) -> Vec<Section> {
    let t = screen.t;
    let mut main = vec![package(
        screen,
        Package::Anr,
        ["title", "anr_text", "repair_anr", "remove_anr_confirm"],
        Vec::new(),
    )];
    if !in_game && Package::Anr.ready(screen.root) {
        main.push(note(t.get("hub_hint")));
    }
    main.push(package(
        screen,
        Package::Recorder,
        [
            "recorder",
            "recorder_text",
            "repair_recorder",
            "remove_recorder_confirm",
        ],
        record::tools(screen, VIEWER),
    ));
    let links = LINKS.map(|(label, url)| Control::Link {
        label: t.get(label).into(),
        url: url.into(),
    });
    vec![
        section(main),
        section(vec![Control::Inline {
            controls: links.into(),
        }]),
    ]
}

fn package(
    screen: &Screen,
    package: Package,
    texts: [&'static str; 4],
    details: Vec<Control>,
) -> Control {
    let [title, text, repair_question, remove_question] = texts.map(|key| screen.t.get(key));
    let versions = screen.versions.as_ref();
    let installed = package
        .ready(screen.root)
        .then(|| package.version(screen.root).unwrap_or_default());
    let id = downloads::component(package);
    Component {
        id,
        language: screen.t.language(),
        title,
        text,
        installed: installed.as_deref(),
        latest: versions
            .and_then(|own| own.latest.get(package.name()))
            .map(String::as_str),
        checked: versions.map(|own| own.checked),
        status: screen.activity.status(id),
        folder: &package.folder(screen.root),
        repair_question,
        remove_question,
        details,
    }
    .card()
}
