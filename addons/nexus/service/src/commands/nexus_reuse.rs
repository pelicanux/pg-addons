//! Files of a profile that the next one can keep instead of extracting and reading them again.
use sha2::{Digest, Sha256};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fs, io::Write, path::{Path, PathBuf}};

/// Size and time of the last change of a file whose content is known.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Stamp(u64, i64, i64);
impl Stamp {
    /// Follows links: what counts is the content.
    pub(super) fn of(path: &Path) -> Option<Self> {
        use std::os::unix::fs::MetadataExt;
        fs::metadata(path).ok().filter(|meta| meta.is_file()).map(|meta| Self(meta.len(), meta.mtime(), meta.mtime_nsec()))
    }
}

/// Where a file came from: its package and the size and CRC of the entry.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Origin { pub package: String, pub size: u64, pub crc: u32 }

#[derive(Clone, Serialize, Deserialize)]
struct Known { origin: Origin, checksum: String, stamp: Stamp }

/// What is known about the files of one profile, kept beside it.
#[derive(Default, Serialize, Deserialize)]
pub(super) struct Contents(BTreeMap<String, Known>);

/// Mod content that nothing rewrites in place. Settings, lists, scripts and plugins are always
/// extracted, because the activation of the mods edits the copy in the profile.
fn fixed(target: &str) -> bool {
    const CONTENT: &[&str] = &[
        "fuz", "wav", "xwm", "lip", "ogg", "mp3", "wem", "bnk", "flac", "dds", "png", "jpg", "tga", "bmp", "nif", "hkx",
        "tri", "egt", "btr", "bto", "bgsm", "bgem", "seq", "bk2", "bik", "mp4", "webm", "ba2", "pak", "utoc", "ucas",
        "ttf", "otf", "swf", "gfx", "archive", "bundle", "assets", "ress",
    ];
    target.rsplit_once('.').is_some_and(|(_, extension)| CONTENT.contains(&extension.to_ascii_lowercase().as_str()))
}

pub(super) fn record(profile: &Path) -> PathBuf {
    profile.with_extension("json")
}

impl Contents {
    pub(super) fn load(profile: &Path) -> Self {
        fs::read(record(profile)).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default()
    }
    pub(super) fn save(&self, profile: &Path) -> Result<(), String> {
        let bytes = serde_json::to_vec(self).map_err(|e| e.to_string())?;
        fs::write(record(profile), bytes).map_err(|e| e.to_string())
    }
    /// Puts in `profile` the file the `previous` one has for `target`, when it is the same entry
    /// of the same package and nobody changed it since.
    pub(super) fn keep(&mut self, previous: &Self, from: &Path, profile: &Path, target: &str, origin: &Origin) -> bool {
        let Some(known) = previous.0.get(target).filter(|known| fixed(target) && known.origin == *origin) else { return false; };
        let old = from.join(target);
        let kept = fs::symlink_metadata(&old).is_ok_and(|meta| meta.is_file())
            && Stamp::of(&old) == Some(known.stamp)
            && fs::hard_link(&old, profile.join(target)).is_ok();
        if kept { self.0.insert(target.into(), known.clone()); }
        kept
    }
    pub(super) fn written(&mut self, target: &str, path: &Path, checksum: String, origin: Origin) {
        if let Some(stamp) = Stamp::of(path) { self.0.insert(target.into(), Known { origin, checksum, stamp }); }
    }
    pub(super) fn forget(&mut self, target: &str) {
        self.0.remove(target);
    }
    /// The checksum of a file of the profile, while it is as it was written.
    pub(super) fn checksum(&self, target: &str, path: &Path) -> Option<String> {
        self.0.get(target).filter(|known| Stamp::of(path) == Some(known.stamp)).map(|known| known.checksum.clone())
    }
}

/// Writes and adds up the checksum in one pass.
pub(super) struct Summing<W> { output: W, hash: Sha256 }
impl<W: Write> Summing<W> {
    pub(super) fn new(output: W) -> Self { Self { output, hash: Sha256::new() } }
    pub(super) fn finish(mut self) -> std::io::Result<String> {
        self.output.flush()?;
        Ok(format!("{:x}", self.hash.finalize()))
    }
}
impl<W: Write> Write for Summing<W> {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        let count = self.output.write(bytes)?;
        self.hash.update(&bytes[..count]);
        Ok(count)
    }
    fn flush(&mut self) -> std::io::Result<()> { self.output.flush() }
}
