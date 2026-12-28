//! Recorder session, in-game bridge and long operations shared by every entry point.
use crate::recorder::Source;
use peligames_addon_kit::{jobs::Jobs, protocol::RpcError};
use peligames_gpu_screen_recorder::{
    capture::{self, library::Details, CaptureManager, CaptureOptions, CaptureStatus},
    capture_overlay::Bridge,
    capture_runtime, paths,
};
use serde_json::{json, Value};
use std::{
    path::Path,
    sync::{Arc, Mutex},
};

pub(crate) fn error(message: impl ToString) -> RpcError {
    RpcError {
        code: -32000,
        message: message.to_string(),
    }
}

pub(crate) type Notify = Arc<dyn Fn(CaptureStatus) + Send + Sync>;

pub(crate) struct Service {
    pub(crate) manager: Arc<CaptureManager>,
    bridge: Mutex<Option<Bridge>>,
    pub(crate) events: Arc<Mutex<Vec<Value>>>,
    pub(crate) runtime: tokio::runtime::Runtime,
    pub(crate) jobs: Jobs,
    pub(crate) recorder: Source,
    #[cfg(feature = "native-ui")]
    pub(crate) native: crate::native::State,
}

impl Service {
    pub(crate) fn new() -> Self {
        Self {
            manager: Arc::new(Default::default()),
            bridge: Mutex::new(None),
            events: Default::default(),
            runtime: tokio::runtime::Builder::new_multi_thread()
                .worker_threads(2)
                .enable_all()
                .build()
                .unwrap(),
            jobs: Default::default(),
            recorder: Default::default(),
            #[cfg(feature = "native-ui")]
            native: Default::default(),
        }
    }

    pub(crate) fn notify(&self) -> Notify {
        let events = self.events.clone();
        #[cfg(feature = "native-ui")]
        let native = self.native.clone();
        Arc::new(move |status| {
            #[cfg(feature = "native-ui")]
            native.start.observe(&status);
            let mut e = events.lock().unwrap();
            if e.len() > 32 {
                e.remove(0);
            }
            e.push(json!({"event":"peligames-capture","payload":status}));
        })
    }

    pub(crate) fn idle(&self) -> bool {
        self.manager.status().phase == "idle"
    }

    /// Lets the in-game panel talk to this service.
    pub(crate) fn ensure_bridge(&self) -> Result<(), String> {
        let mut bridge = self.bridge.lock().unwrap();
        if bridge.is_none() {
            let root = paths::app_root()?;
            let bindings = capture::context::Bindings::new(root.clone());
            let manager = self.manager.clone();
            let notify = self.notify();
            let events = self.events.clone();
            *bridge = Some(Bridge::start(
                &root,
                Arc::new(move |command, peer| {
                    bindings.reply(
                        &manager,
                        command,
                        peer,
                        notify.clone(),
                        |selected| {
                            let mut queue = events.lock().unwrap();
                            if queue.len() >= 32 {
                                queue.remove(0);
                            }
                            queue.push(json!({"event":"capture-selection-changed","payload":{"game_key":selected.game_key,"selection":selected.selection}}));
                        },
                        capture::encoder_support,
                    )
                }),
            )?);
        }
        Ok(())
    }

    pub(crate) fn prepare(&self, options: &CaptureOptions) -> Result<(), String> {
        capture::validate(options)?;
        self.ensure_bridge()?;
        capture::save_settings(options)
    }

    /// The start still in progress must not hold back its own cancellation.
    pub(crate) fn cancels(&self, action: &str) -> bool {
        action == "stop" && self.manager.status().phase == "starting"
    }

    /// Runs a capture action as a job, except a cancellation.
    pub(crate) fn session_action(
        &self,
        action: &str,
        describe: impl FnOnce(String) -> String + Send + 'static,
    ) -> Result<Value, RpcError> {
        if self.cancels(action) {
            let status = self
                .manager
                .action(action, self.notify())
                .map_err(|message| error(describe(message)))?;
            return serde_json::to_value(status).map_err(error);
        }
        let manager = self.manager.clone();
        let notify = self.notify();
        let action = action.to_owned();
        self.blocking_job(move || {
            serde_json::to_value(manager.action(&action, notify).map_err(describe)?)
                .map_err(|e| e.to_string())
        })
    }

    pub(crate) fn blocking_job(
        &self,
        work: impl FnOnce() -> Result<Value, String> + Send + 'static,
    ) -> Result<Value, RpcError> {
        let id = self.jobs.start(&self.runtime, move |_| async move {
            tokio::task::spawn_blocking(work)
                .await
                .map_err(|e| e.to_string())?
        })?;
        Ok(json!({"job":id}))
    }

    /// Downloads and unpacks the pinned recorder.
    pub(crate) fn download_runtime(&self) -> Result<Value, RpcError> {
        if !self.idle() {
            return Err(error("Stop the active capture first"));
        }
        let (manager, recorder) = (self.manager.clone(), self.recorder.clone());
        let id = self.jobs.start(&self.runtime, move |progress| async move {
            let package = recorder.fetch(progress.clone()).await?;
            let active = move || manager.status().phase != "idle";
            recorder.keep(package, progress, active).await?;
            serde_json::to_value(capture_runtime::status()?).map_err(|e| e.to_string())
        })?;
        Ok(json!({"job":id}))
    }
}

impl Drop for Service {
    fn drop(&mut self) {
        if let Some(bridge) = self.bridge.lock().unwrap().take() {
            bridge.shutdown();
        }
        self.manager.shutdown();
    }
}

/// Cached thumbnail of a clip, embedded so that the interface needs no file access.
pub(crate) fn preview(details: &Details) -> Option<String> {
    use base64::Engine;
    let cache = paths::app_path("CaptureLibrary")
        .ok()?
        .canonicalize()
        .ok()?;
    let file = Path::new(details.thumbnail.as_ref()?).canonicalize().ok()?;
    if !file.starts_with(cache) || std::fs::metadata(&file).ok()?.len() > 256 * 1024 {
        return None;
    }
    let bytes = std::fs::read(file).ok()?;
    Some(format!(
        "data:image/jpeg;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(bytes)
    ))
}
