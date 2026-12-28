//! Data and thumbnails of the videos on screen, read in the background: each one can take
//! many seconds, and a view has to answer at once.
use crate::service::{preview, Service};
use peligames_gpu_screen_recorder::capture::{
    library::{self, Details},
    Clip,
};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard},
    time::{Duration, Instant},
};

/// Wait before trying again a video that gave no thumbnail.
const RETRY: Duration = Duration::from_secs(60);

#[derive(Clone, Default)]
pub(super) struct Known {
    pub(super) details: Details,
    pub(super) preview: Option<String>,
}

struct Entry {
    /// Size and date the data was read for.
    version: (u64, u64),
    read_at: Instant,
    known: Known,
}

impl Entry {
    fn serves(&self, clip: &Clip, generate: bool) -> bool {
        // The recording in progress changes at each view, and there is nothing to read in it yet.
        !generate
            || self.version == (clip.bytes, clip.modified)
                && (self.known.preview.is_some()
                    || !self.known.details.pending && self.read_at.elapsed() < RETRY)
    }
}

#[derive(Default)]
struct Shelf {
    entries: HashMap<String, Entry>,
    reading: bool,
}

type Reader = fn(&Path, &Path, bool) -> Result<Details, String>;

#[derive(Clone)]
pub(super) struct Clips {
    shelf: Arc<Mutex<Shelf>>,
    reader: Reader,
}

impl Default for Clips {
    fn default() -> Self {
        Self::reading_with(library::details)
    }
}

impl Clips {
    pub(super) fn reading_with(reader: Reader) -> Self {
        Self {
            shelf: Default::default(),
            reader,
        }
    }

    fn shelf(&self) -> MutexGuard<'_, Shelf> {
        self.shelf.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub(super) fn reading(&self) -> bool {
        self.shelf().reading
    }

    /// What is known now about these videos; the rest arrives on the next views.
    pub(super) fn read(&self, service: &Service, folder: &Path, clips: &[Clip]) -> Vec<Known> {
        let mut shelf = self.shelf();
        shelf
            .entries
            .retain(|path, _| clips.iter().any(|clip| clip.path == *path));
        // Reading a video competes with the recorder for the machine.
        let generate = service.idle() && service.native.start.pending().is_none();
        let missing: Vec<_> = clips
            .iter()
            .filter(|clip| {
                !shelf
                    .entries
                    .get(&clip.path)
                    .is_some_and(|entry| entry.serves(clip, generate))
            })
            .map(|clip| (clip.path.clone(), (clip.bytes, clip.modified)))
            .collect();
        if !shelf.reading && !missing.is_empty() {
            shelf.reading = true;
            let shared = self.clone();
            let manager = service.manager.clone();
            let folder = folder.to_owned();
            std::thread::spawn(move || {
                shared.fill(&folder, missing, || {
                    generate && manager.status().phase == "idle"
                })
            });
        }
        clips
            .iter()
            .map(|clip| {
                shelf
                    .entries
                    .get(&clip.path)
                    .map(|entry| entry.known.clone())
                    .unwrap_or_default()
            })
            .collect()
    }

    fn fill(&self, folder: &Path, missing: Vec<(String, (u64, u64))>, generate: impl Fn() -> bool) {
        for (path, version) in missing {
            // A video that vanished or is still being written is looked at again later.
            let details =
                (self.reader)(folder, &PathBuf::from(&path), generate()).unwrap_or_default();
            let known = Known {
                preview: preview(&details),
                details,
            };
            self.shelf().entries.insert(
                path,
                Entry {
                    version,
                    read_at: Instant::now(),
                    known,
                },
            );
        }
        self.shelf().reading = false;
    }
}
