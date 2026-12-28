//! What stops MAKO from working in this game. The person sees one reason at a time, with what
//! to do about it.
use super::{Game, MANAGE, RECHECK, USE_DOWNLOADED};
use crate::native::{button, dll_picker, fields, Text};
use peligames_addon_kit::native_ui::{Control, StatusTone};
use peligames_mako::{
    settings::requires_dll,
    support::{check_local_fg, CONFLICTING_OPTIONS},
    Failure,
};
use std::path::Path;

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Blocker {
    /// The host opens these games without the add-on.
    FlatpakLauncher,
    Directory,
    /// Nothing is downloaded.
    Runtime,
    /// The version this game uses is gone, but another one is downloaded.
    Version {
        missing: String,
        downloaded: String,
    },
    Options(Vec<&'static str>),
    OptiScaler,
    Dll,
}

/// The first reason, from what everything depends on to what only some choices need.
pub(super) fn find(game: &Game) -> Option<Blocker> {
    if game.launch.flatpak {
        return Some(Blocker::FlatpakLauncher);
    }
    let Some(directory) = &game.launch.directory else {
        return Some(Blocker::Directory);
    };
    if !game.installed {
        return Some(match game.downloaded() {
            Some(downloaded) => Blocker::Version {
                missing: game.saved.runtime_version.clone(),
                downloaded: downloaded.into(),
            },
            None => Blocker::Runtime,
        });
    }
    let conflicts: Vec<_> = CONFLICTING_OPTIONS
        .into_iter()
        .filter(|option| game.launch.options.iter().any(|on| on == option))
        .collect();
    if !conflicts.is_empty() {
        return Some(Blocker::Options(conflicts));
    }
    if check_local_fg(directory).is_err_and(|e| e == Failure::OptiScaler.code()) {
        return Some(Blocker::OptiScaler);
    }
    let dll = if game.enabled {
        peligames_mako::lossless_dll(Path::new(&game.saved.dll))
    } else {
        game.find_dll(&game.saved).is_some()
    };
    (requires_dll(&game.saved) && !dll).then_some(Blocker::Dll)
}

pub(super) fn card(t: Text, blocker: &Blocker) -> Control {
    use StatusTone::{Accent, Danger};
    let title = |key| t.get(key).to_owned();
    let (tone, icon, title, hint, action) = match blocker {
        Blocker::Directory => (
            Danger,
            "folderSearch",
            title("blocker.directory"),
            t.get("blocker.directory.hint"),
            Some(button(RECHECK, t.get("recheck"))),
        ),
        Blocker::Runtime => (
            Danger,
            "download",
            title("blocker.runtime"),
            t.get("blocker.runtime.hint"),
            Some(button(MANAGE, t.get("open_manage"))),
        ),
        Blocker::Version {
            missing,
            downloaded,
        } => (
            Danger,
            "download",
            t.with("blocker.version", "version", missing),
            t.get("blocker.version.hint"),
            Some(button(
                USE_DOWNLOADED,
                t.with("blocker.version.use", "version", downloaded),
            )),
        ),
        Blocker::FlatpakLauncher => (
            Danger,
            "hub-package",
            title("blocker.flatpak_launcher"),
            t.get("blocker.flatpak_launcher.hint"),
            None,
        ),
        Blocker::Options(options) => (
            Danger,
            "runner-warning",
            t.with("blocker.options", "options", &names(t, options)),
            t.get("blocker.options.hint"),
            None,
        ),
        Blocker::OptiScaler => (
            Danger,
            "runner-warning",
            title("blocker.optiscaler"),
            t.get("blocker.optiscaler.hint"),
            Some(button(RECHECK, t.get("recheck"))),
        ),
        Blocker::Dll => (
            Accent,
            "menu-document",
            title("blocker.dll"),
            t.get("blocker.dll.hint"),
            Some(dll_picker(t, fields::GAME_DLL)),
        ),
    };
    Control::StatusCard {
        icon: icon.into(),
        tone,
        title,
        subtitle: hint.into(),
        body: Vec::new(),
        actions: action.into_iter().collect(),
    }
}

/// The options as the person finds them in the game's settings, in one sentence.
fn names(t: Text, options: &[&str]) -> String {
    let names: Vec<_> = options
        .iter()
        .map(|option| {
            t.get(match *option {
                "hdr" => "option.hdr",
                "mlfg" => "option.mlfg",
                "vkd3d_latency" => "option.vkd3d_latency",
                "vulkan_latency" => "option.vulkan_latency",
                _ => "option.obs_capture",
            })
        })
        .collect();
    match names.split_last() {
        Some((last, rest)) if !rest.is_empty() => {
            format!("{} {} {last}", rest.join(", "), t.get("and"))
        }
        _ => names.concat(),
    }
}
