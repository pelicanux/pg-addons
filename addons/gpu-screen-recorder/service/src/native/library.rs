//! Tab "Videos": find, open and rename what was recorded of this game.
use super::{clips::Known, game::Game, note, refusal::refuse, Screen, Text};
use crate::service::{error, Service};
use peligames_addon_kit::{
    native_ui::{Category, Control, MediaCard},
    protocol::RpcError,
};
use peligames_gpu_screen_recorder::{
    capture::{
        self,
        library::{self, AutomaticName, Details},
        Clip,
    },
    failure::FailureKind,
};
use serde_json::{json, Value};
use std::{
    hash::{DefaultHasher, Hash, Hasher},
    path::{Path, PathBuf},
};

const ID: &str = "library";
const PAGE: usize = 12;
/// Thumbnails that fit in one answer to the launcher, together with everything else.
const PREVIEWS_BYTES: usize = 700 * 1024;

pub(super) fn category(screen: &Screen, game: &Game) -> Category {
    super::category(
        screen.t,
        ID,
        "library-play",
        "",
        controls(screen, game).unwrap_or_else(|_| vec![empty(screen.t, "clips_unreadable")]),
    )
}

fn controls(screen: &Screen, game: &Game) -> Result<Vec<Control>, String> {
    let t = screen.t;
    let folder = capture::output_folder(&game.key, &game.name)?;
    let clips = capture::clips(&game.key, &game.name)?;
    let mut controls = Vec::new();
    if screen.capturing() {
        controls.push(note(t, "clips_capturing"));
    }
    if clips.is_empty() {
        controls.push(empty(t, "clips_empty"));
        return Ok(controls);
    }
    let place = screen.service.native.place(game);
    let pages = clips.len().div_ceil(PAGE);
    // Videos may have been deleted since the page was opened.
    let page = place.page.min(pages - 1);
    screen.service.native.go(game, |place| place.page = page);
    let visible = &clips[page * PAGE..clips.len().min((page + 1) * PAGE)];
    let mut known = screen
        .service
        .native
        .clips
        .read(screen.service, &folder, visible);
    limit_previews(&mut known);
    if known.iter().any(|known| known.details.missing_tools) {
        controls.push(note(t, "clips_tools"));
    }
    controls.push(Control::Toolbar {
        text: match clips.len() {
            1 => t.get("clips_one"),
            count => t.with("clips_many", &[("count", &count.to_string())]),
        },
        controls: vec![folder_button(t, &folder)],
    });
    controls.push(Control::MediaGrid {
        items: visible
            .iter()
            .zip(&known)
            .map(|(clip, known)| card(t, clip, known))
            .collect(),
    });
    if pages > 1 {
        controls.push(Control::Pagination {
            page: page as u32 + 1,
            total_pages: pages as u32,
            prev_id: "library.previous".into(),
            next_id: "library.next".into(),
            page_size_id: None,
            page_size: None,
            page_sizes: Vec::new(),
            enabled: true,
        });
    }
    let selected = visible
        .iter()
        .zip(&known)
        .find(|(clip, _)| place.clip.as_ref() == Some(&clip.path));
    if let Some((clip, known)) = selected {
        controls.push(dialog(t, clip, known, &folder, !screen.capturing()));
    }
    Ok(controls)
}

fn empty(t: &Text, key: &str) -> Control {
    Control::EmptyState {
        title: t.get(key),
        subtitle: t.get(&format!("{key}_hint")),
        actions: Vec::new(),
    }
}

fn folder_button(t: &Text, folder: &Path) -> Control {
    Control::FolderButton {
        label: t.get("open_folder"),
        path: folder.into(),
    }
}

/// Older thumbnails can be larger. One left out only loses the picture.
fn limit_previews(known: &mut [Known]) {
    let mut total = 0;
    for known in known {
        total += known.preview.as_ref().map_or(0, String::len);
        if total > PREVIEWS_BYTES {
            known.preview = None;
        }
    }
}

fn card(t: &Text, clip: &Clip, known: &Known) -> MediaCard {
    MediaCard {
        id: format!("library.clip.{}", identity(clip)),
        title: title(t, clip),
        subtitle: String::new(),
        meta: facts(t, clip, &known.details),
        summary: String::new(),
        image_url: known.preview.clone(),
        badge: None,
        loading: false,
        enabled: true,
    }
}

fn dialog(t: &Text, clip: &Clip, known: &Known, folder: &Path, editable: bool) -> Control {
    let title = title(t, clip);
    Control::Dialog {
        title: title.clone(),
        icon: "library-play".into(),
        close_id: "library.close".into(),
        close_label: t.get("close"),
        wide: false,
        controls: vec![
            Control::MediaHero {
                title: title.clone(),
                subtitle: facts(t, clip, &known.details),
                hint: String::new(),
                image_url: known.preview.clone(),
                actions: Vec::new(),
            },
            Control::Input {
                // One field per video, so that text typed for another one never shows up here.
                id: format!("library.rename.{}", identity(clip)),
                label: t.get("clip_name"),
                placeholder: String::new(),
                value: title,
                submit_label: t.get("clip_save"),
                enabled: editable,
            },
        ],
        footer: vec![
            folder_button(t, folder),
            super::button(t, "library.open.primary", "clip_open"),
        ],
    }
}

fn identity(clip: &Clip) -> String {
    let mut hasher = DefaultHasher::new();
    clip.path.hash(&mut hasher);
    format!("{:016x}", hasher.finish())
}

/// The name in the folder, unless it is the technical one the recorder gave.
fn title(t: &Text, clip: &Clip) -> String {
    let named = library::automatic_name(&clip.title).zip(library::moment(clip.modified));
    let Some((kind, moment)) = named else {
        return clip.title.clone();
    };
    let two = |value: u8| format!("{value:02}");
    let date = t.with(
        "clip_date",
        &[
            ("year", &moment.year.to_string()),
            ("month", &two(moment.month)),
            ("day", &two(moment.day)),
            ("hour", &two(moment.hour)),
            ("minute", &two(moment.minute)),
        ],
    );
    let key = match kind {
        AutomaticName::Recording => "clip_recording",
        AutomaticName::Replay => "clip_replay",
    };
    t.with(key, &[("date", &date)])
}

fn facts(t: &Text, clip: &Clip, details: &Details) -> String {
    let duration = details
        .duration
        .map(|seconds| t.duration(seconds.round() as u64));
    let size = details
        .width
        .zip(details.height)
        .map(|(width, height)| format!("{width}×{height}"));
    [duration, size, Some(t.size(clip.bytes))]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" · ")
}

pub(super) fn action(
    service: &Service,
    t: &Text,
    game: &Game,
    id: &str,
    value: &str,
) -> Result<Value, RpcError> {
    let go = |change: &dyn Fn(&mut super::state::Place)| {
        service.native.go(game, change);
        Ok(Value::Null)
    };
    match id {
        "library.previous" => return go(&|place| place.page = place.page.saturating_sub(1)),
        "library.next" => return go(&|place| place.page += 1),
        "library.close" => return go(&|place| place.clip = None),
        "library.open.primary" => {
            let folder = capture::output_folder(&game.key, &game.name)
                .map_err(|detail| refuse(service, t, Some(game), ID, "clips_unreadable", detail))?;
            let file = library::validate_file(&folder, &selected(service, t, game)?)
                .map_err(|_| error(t.get("clip_missing")))?;
            return Ok(json!({"open_file": file}));
        }
        _ => {}
    }
    if let Some(chosen) = id.strip_prefix("library.clip.") {
        let clip = capture::clips(&game.key, &game.name)
            .map_err(|detail| refuse(service, t, Some(game), ID, "clips_unreadable", detail))?
            .into_iter()
            .find(|clip| identity(clip) == chosen)
            .ok_or_else(|| error(t.get("clip_missing")))?;
        return go(&|place| place.clip = Some(clip.path.clone()));
    }
    if !id.starts_with("library.rename.") {
        return Err(error("Unknown video action"));
    }
    if service.native.start.pending().is_some() {
        return Err(error(t.get("clips_capturing")));
    }
    let file = selected(service, t, game)?;
    let renamed = service
        .manager
        .rename_clip(&game.key, &game.name, &file, value)
        .map_err(|failure| match failure.kind {
            FailureKind::InvalidName => error(t.get("rename_invalid")),
            FailureKind::NameTaken => error(t.get("rename_taken")),
            FailureKind::Busy => error(t.get("clips_capturing")),
            _ if !file.exists() => error(t.get("clip_missing")),
            _ => refuse(service, t, Some(game), ID, "rename_failed", failure.message),
        })?;
    // Stays open with the new name, ready to be watched.
    go(&|place| place.clip = Some(renamed.path.clone()))
}

fn selected(service: &Service, t: &Text, game: &Game) -> Result<PathBuf, RpcError> {
    service
        .native
        .place(game)
        .clip
        .map(PathBuf::from)
        .ok_or_else(|| error(t.get("clip_missing")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thumbnails_never_exceed_what_one_answer_carries() {
        let known = |bytes: usize| Known {
            preview: Some("a".repeat(bytes)),
            ..Default::default()
        };
        let mut page = vec![
            known(PREVIEWS_BYTES / 2),
            known(PREVIEWS_BYTES / 2),
            known(1),
        ];
        limit_previews(&mut page);
        assert!(page[0].preview.is_some() && page[1].preview.is_some());
        assert!(page[2].preview.is_none());
    }

    #[test]
    fn facts_show_only_what_is_known() {
        let t = Text::new("pt-BR");
        let clip = Clip {
            title: "Minha partida".into(),
            name: "Minha partida.mkv".into(),
            path: "/videos/Minha partida.mkv".into(),
            bytes: 13_002_342,
            modified: 0,
        };
        assert_eq!(facts(&t, &clip, &Details::default()), "12,4 MB");
        let details = Details {
            duration: Some(34.6),
            width: Some(1920),
            height: Some(1080),
            ..Default::default()
        };
        assert_eq!(facts(&t, &clip, &details), "35 s · 1920×1080 · 12,4 MB");
        assert_eq!(title(&t, &clip), "Minha partida");
    }
}
