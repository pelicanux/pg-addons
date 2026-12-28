//! What stops AFMF in a game, one reason at a time, and advice for games that may need more.
use super::{button, Control, Launch, Text, OPEN_MANAGEMENT};
use crate::launcher::CONFLICTING_OPTIONS;
use peligames_addon_kit::native_ui::StatusTone;
use peligames_afmf::support::{self, Executable};

/// In order of priority: only the first one that applies is shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Blocker {
    OldLauncher,
    Running,
    MissingComponent,
    OtherGenerator,
    Flatpak,
    Linux32,
    Unregistered,
    MissingMangoHud,
}

impl Blocker {
    /// Title and explanation, for a game where AFMF is on or off.
    fn texts(self, on: bool) -> (&'static str, Option<&'static str>) {
        match self {
            Self::OldLauncher => ("blocked_old_launcher", None),
            Self::Running => ("blocked_running", None),
            Self::MissingComponent => ("blocked_component", Some("blocked_component_hint")),
            Self::OtherGenerator if on => ("blocked_will_not_open", Some("blocked_generator_hint")),
            Self::OtherGenerator => ("blocked_generator", Some("blocked_generator_hint")),
            Self::Flatpak => ("blocked_flatpak", Some("blocked_flatpak_hint")),
            Self::Linux32 => ("blocked_linux_32", None),
            Self::Unregistered => ("blocked_unregistered", None),
            Self::MissingMangoHud if on => ("blocked_will_not_open", Some("blocked_mangohud_hint")),
            Self::MissingMangoHud => ("blocked_mangohud", Some("blocked_mangohud_hint")),
        }
    }

    pub(super) fn title(self, on: bool) -> &'static str {
        self.texts(on).0
    }

    pub(super) fn card(self, t: Text, on: bool) -> Control {
        let (title, hint) = self.texts(on);
        let muted = matches!(self, Self::Running | Self::Linux32 | Self::Unregistered);
        Control::StatusCard {
            icon: if muted {
                "library-info"
            } else {
                "runner-warning"
            }
            .into(),
            tone: if muted {
                StatusTone::Muted
            } else {
                StatusTone::Danger
            },
            title: t.get(title).into(),
            subtitle: hint.map_or("", |hint| t.get(hint)).into(),
            body: Vec::new(),
            actions: if self == Self::MissingComponent {
                vec![button(OPEN_MANAGEMENT, t.get("open_manage"), true)]
            } else {
                Vec::new()
            },
        }
    }

    /// Why AFMF cannot be turned on.
    pub(super) fn refusal(self, t: Text) -> String {
        if self == Self::MissingComponent {
            return t.get("download_first").into();
        }
        let (title, hint) = self.texts(false);
        hint.map_or_else(
            || t.get(title).into(),
            |hint| format!("{}. {}", t.get(title), t.get(hint)),
        )
    }
}

pub(super) fn find(
    launch: Option<&Launch>,
    running: bool,
    ready: bool,
    monitoring_ready: impl FnOnce() -> bool,
) -> Option<Blocker> {
    let Some(launch) = launch else {
        return Some(Blocker::OldLauncher);
    };
    let support = support_code(launch);
    let conflict = |option: &String| CONFLICTING_OPTIONS.contains(&option.as_str());
    if running {
        Some(Blocker::Running)
    } else if !ready {
        Some(Blocker::MissingComponent)
    } else if launch.options.iter().any(conflict) {
        Some(Blocker::OtherGenerator)
    } else if support == "flatpak" {
        Some(Blocker::Flatpak)
    } else if support == "native-32-bit" {
        Some(Blocker::Linux32)
    } else if !launch.supported {
        Some(Blocker::Unregistered)
    } else if launch.monitoring && !monitoring_ready() {
        Some(Blocker::MissingMangoHud)
    } else {
        None
    }
}

/// One line for a game that can use AFMF, but may need something else.
pub(super) fn advice(launch: &Launch, enabled: bool) -> Option<&'static str> {
    if !enabled && !launch.competing.is_empty() {
        return Some("note_competing");
    }
    match support_code(launch) {
        "requires-wow64" => Some("note_wow64"),
        "unknown" => Some("note_unknown"),
        _ => None,
    }
}

fn support_code(launch: &Launch) -> &'static str {
    support::inspect(Executable {
        bits: launch.executable.bits,
        windows: launch.executable.windows,
        flatpak: launch.flatpak,
    })
    .map_or("unknown", |support| support.code)
}
