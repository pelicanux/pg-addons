//! A component folder and a game folder shaped like the official packages, in a temporary place.
use crate::{
    failure::Failure,
    game::{ANR, RECORDER},
    origin::{Answer, Arrived, Asset, Origin, Release},
};
use std::{
    env, fs,
    io::{Cursor, Write},
    path::{Path, PathBuf},
    process,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
};
use tokio::sync::Semaphore;

pub const OPTISCALER: &str = "; comment\n[Upscalers]\nDx12Upscaler=dlss\n[FrameGen]\nFGInput=nvngxfg\nFGNvngxReplacement=Apex Neural Rendering FG\nDisableHudless=auto\n[Menu]\nOverlayMenu=auto\nScale=auto\nShortcutKey=auto\nShowFps=auto\n";
const ANR_PROFILE: &str =
    "; ANR FG\npath = auto\nnits_per_unit = 80\nmax_generated = 5\nscene_cut = 1\n";
const RECORDER_PROFILE: &str = "record_key = F6\ncapture_key = F9\ncapture_frames = 8\nforward =\n";

pub struct Fixture {
    base: PathBuf,
    pub root: PathBuf,
    pub game: PathBuf,
}

impl Fixture {
    pub fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let base = env::temp_dir().join(format!(
            "peligames-anr-test-{}-{}",
            process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&base);
        let own = Self {
            root: base.join("component"),
            game: base.join("game"),
            base,
        };
        fs::create_dir_all(&own.root).unwrap();
        fs::create_dir_all(&own.game).unwrap();
        own
    }

    /// The downloaded ANR.
    pub fn anr(&self) {
        let package = self.root.join("anr-fg");
        put(&package.join("version.txt"), "FG-V.1");
        put(&package.join("full/game/dxgi.dll"), "optiscaler");
        put(&package.join("full/game/OptiScaler.ini"), OPTISCALER);
        for folder in ["full/game/OptiScaler/custom", "addon"] {
            let files = package.join(folder).join(ANR).join("dlssg");
            put(&files.join("nvngx_dlssg.dll"), "anr");
            put(&files.join("nr_fg.ini"), ANR_PROFILE);
        }
    }

    /// The downloaded nr-record, inside a folder named after its version.
    pub fn recorder(&self) {
        let package = self.root.join("nr-record");
        put(&package.join("version.txt"), "1.2");
        let files = package
            .join("nr-record-1.2-linux/capture/OptiScaler/custom")
            .join(RECORDER);
        put(&files.join("dlssg/nr_record.ini"), RECORDER_PROFILE);
        put(&files.join("dlss/nr_record.ini"), "record_key = F6\n");
    }

    /// Writes a file of the game.
    pub fn write(&self, name: &str, text: &str) {
        put(&self.game.join(name), text);
    }

    pub fn read(&self, name: &str) -> String {
        fs::read_to_string(self.game.join(name)).unwrap()
    }

    pub fn has(&self, name: &str) -> bool {
        self.game.join(name).exists()
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.base);
    }
}

fn put(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

/// A ZIP with these files.
pub fn zip(files: &[&str]) -> Vec<u8> {
    let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for name in files {
        let options = zip::write::FileOptions::default();
        writer.start_file(*name, options).unwrap();
        writer.write_all(b"new").unwrap();
    }
    writer.finish().unwrap().into_inner()
}

/// Stands for GitHub, with the versions of ANR that the test publishes. Half of each file
/// arrives at once and the rest waits for `deliver`.
pub struct Source {
    published: Mutex<Vec<String>>,
    pub questions: AtomicU64,
    deliveries: Arc<Semaphore>,
    silent: AtomicBool,
}

impl Source {
    pub fn new() -> Self {
        Self {
            published: Mutex::default(),
            questions: AtomicU64::new(0),
            deliveries: Arc::new(Semaphore::new(0)),
            silent: AtomicBool::new(false),
        }
    }

    /// Newest first. Without any, there is no answer.
    pub fn publish(&self, versions: &[&str]) {
        *self.published.lock().unwrap() = versions.iter().map(|own| (*own).into()).collect();
    }

    /// The next questions stay without an answer.
    pub fn wait(&self) {
        self.silent.store(true, Ordering::Relaxed);
    }

    pub fn deliver(&self, files: usize) {
        self.deliveries.add_permits(files);
    }
}

fn package(url: &str) -> Vec<u8> {
    zip(if url.ends_with("-full.zip") {
        &["game/dxgi.dll"]
    } else {
        &["Apex Neural Rendering FG/dlssg/nvngx_dlssg.dll"]
    })
}

impl Origin for Source {
    fn releases(&self) -> Answer<Vec<Release>> {
        self.questions.fetch_add(1, Ordering::Relaxed);
        let asset = |name: String| Asset {
            size: package(&name).len() as u64,
            browser_download_url: format!("https://example.com/{name}"),
            name,
        };
        let versions = self.published.lock().unwrap();
        let releases: Vec<_> = versions
            .iter()
            .map(|version| Release {
                draft: false,
                tag_name: version.clone(),
                assets: ["full", "addon"]
                    .map(|kind| asset(format!("{version}-{kind}.zip")))
                    .into(),
            })
            .collect();
        let silent = self.silent.load(Ordering::Relaxed);
        Box::pin(async move {
            if silent {
                std::future::pending::<()>().await;
            }
            if releases.is_empty() {
                return Err(Failure::Network("no route".into()));
            }
            Ok(releases)
        })
    }

    fn file(&self, url: String, _: u64, arrived: Arrived) -> Answer<Vec<u8>> {
        let deliveries = self.deliveries.clone();
        Box::pin(async move {
            let content = package(&url);
            let half = content.len() as u64 / 2;
            arrived(half);
            deliveries.acquire().await.unwrap().forget();
            arrived(content.len() as u64 - half);
            Ok(content)
        })
    }
}
