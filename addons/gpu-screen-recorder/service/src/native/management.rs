//! Tab "Manage": only the recorder itself.
use super::{downloads, link, note, Screen, PROJECT};
use crate::service::Service;
use peligames_addon_kit::{
    managed::{Component, Particular},
    native_ui::{Category, Control},
};
use peligames_gpu_screen_recorder::capture_runtime::{self, RuntimeStatus};
use std::path::PathBuf;

pub(super) const ID: &str = "management";
const ICON: &str = "settings";
const PORTABLE: &str = "https://github.com/pkgforge-dev/gpu-screen-recorder-AppImage";

/// Which recorder a capture would use.
pub(super) enum Recorder {
    Missing,
    /// Installed by the system, without the controls that PeliGames needs.
    Outdated,
    System(Option<String>),
    /// The one that this add-on downloaded.
    Managed,
}

impl Recorder {
    pub(super) fn find(service: &Service) -> Self {
        let runtime = service.native.runtime();
        let managed = runtime
            .filter(|runtime| runtime.installed)
            .map(|_| Self::Managed);
        match service.native.support() {
            Some(Ok(support)) if !support.installed => Self::Missing,
            Some(Ok(support)) if !support.ipc => Self::Outdated,
            Some(Ok(support)) => managed.unwrap_or(Self::System(support.executable)),
            // It exists but did not answer: the attempt to record gives the real reason.
            Some(Err(_)) | None => managed.unwrap_or(Self::System(None)),
        }
    }

    pub(super) fn ready(&self) -> bool {
        matches!(self, Self::System(_) | Self::Managed)
    }
}

pub(super) fn category(screen: &Screen) -> Category {
    let t = screen.t;
    let own_work = screen.service.native.activity.running();
    // Another task of the recorder; the card tells about its own.
    let busy = !own_work && screen.service.jobs.idle().is_err();
    let mut controls = Vec::new();
    if screen.capturing() {
        controls.push(note(t, "manage_locked"));
    } else if busy {
        controls.push(note(t, "operation_running"));
    }
    match &screen.recorder {
        Recorder::Outdated => controls.push(note(t, "recorder_outdated")),
        Recorder::System(path) => controls.push(system(screen, path.clone())),
        Recorder::Missing | Recorder::Managed => {}
    }
    controls.push(card(screen, screen.capturing() || busy));
    if screen.recorder.ready() && screen.game.is_none() {
        controls.push(note(t, "open_a_game"));
    }
    controls.push(Control::Inline {
        controls: vec![
            link(t, "project_link", PROJECT),
            link(t, "portable_link", PORTABLE),
        ],
    });
    let mut category = super::category(t, ID, ICON, "", controls);
    // The card already carries the title and the explanation.
    category.hide_header = true;
    category
}

/// A recorder of the system is enough; the card below it is about the other one.
fn system(screen: &Screen, path: Option<String>) -> Control {
    let t = screen.t;
    Control::FormCard {
        heading: Box::new(Control::IconHeading {
            icon: "matrix-screen".into(),
            title: super::TITLE.into(),
            subtitle: String::new(),
            actions: Vec::new(),
        }),
        badge: String::new(),
        body: vec![Control::StatusStrip {
            badge: t.get("recorder_system"),
            detail: path.unwrap_or_default(),
            success: true,
            actions: Vec::new(),
        }],
    }
}

fn card(screen: &Screen, locked: bool) -> Control {
    let t = screen.t;
    let runtime = screen.service.native.runtime();
    let stored = runtime.as_ref().and_then(|own| own.stored.as_deref());
    let ready = runtime.as_ref().is_some_and(|own| own.installed);
    let (title, text) = if matches!(screen.recorder, Recorder::System(_)) {
        (t.get("use_managed"), t.get("use_managed_hint"))
    } else {
        (super::TITLE.into(), t.get("recorder_text"))
    };
    let size = runtime.as_ref().filter(|own| own.installed).map(|own| {
        let text = format!("{} · {}", t.size(own.bytes), t.get("portable_package"));
        Control::Text {
            label: String::new(),
            text,
        }
    });
    let component = Component {
        id: downloads::ID,
        language: t.language(),
        title: &title,
        text: &text,
        installed: stored,
        latest: Some(capture_runtime::VERSION),
        checked: None,
        status: screen.service.native.activity.status(downloads::ID),
        folder: &folder(runtime.as_ref()),
        repair_question: &t.get("repair_confirm"),
        remove_question: &t.get("remove_confirm"),
        details: size.into_iter().collect(),
    };
    component.card_of(Particular {
        // Each version of the add-on downloads the version it was made for.
        fixed: true,
        incomplete: !ready && stored == Some(capture_runtime::VERSION),
        locked,
        ..Default::default()
    })
}

fn folder(runtime: Option<&RuntimeStatus>) -> PathBuf {
    runtime
        .map(|own| PathBuf::from(&own.directory))
        .unwrap_or_default()
}
