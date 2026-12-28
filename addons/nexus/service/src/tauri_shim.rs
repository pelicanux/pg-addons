//! Minimal runtime bridge replacing Tauri's AppHandle/State/Emitter inside the add-on service.
use serde::Serialize;
use serde_json::Value;
use std::{
    ops::Deref,
    sync::{Mutex, OnceLock},
};

static SERVICE_RUNTIME: OnceLock<tokio::runtime::Handle> = OnceLock::new();
static FALLBACK_RUNTIME: OnceLock<tokio::runtime::Runtime> = OnceLock::new();

pub fn set_runtime_handle(handle: tokio::runtime::Handle) {
    let _ = SERVICE_RUNTIME.set(handle);
}

pub mod async_runtime {
    fn fallback_handle() -> &'static tokio::runtime::Handle {
        super::SERVICE_RUNTIME.get().unwrap_or_else(|| {
            super::FALLBACK_RUNTIME
                .get_or_init(|| {
                    tokio::runtime::Builder::new_multi_thread()
                        .enable_all()
                        .worker_threads(2)
                        .build()
                        .expect("nexus fallback tokio runtime")
                })
                .handle()
        })
    }

    pub fn spawn<F>(future: F) -> tokio::task::JoinHandle<F::Output>
    where
        F: std::future::Future + Send + 'static,
        F::Output: Send + 'static,
    {
        if let Ok(handle) = tokio::runtime::Handle::try_current() {
            handle.spawn(future)
        } else {
            fallback_handle().spawn(future)
        }
    }

    pub fn spawn_blocking<F, R>(func: F) -> tokio::task::JoinHandle<R>
    where
        F: FnOnce() -> R + Send + 'static,
        R: Send + 'static,
    {
        if let Ok(handle) = tokio::runtime::Handle::try_current() {
            handle.spawn_blocking(func)
        } else {
            fallback_handle().spawn_blocking(func)
        }
    }
}

#[derive(Clone, Default)]
pub struct AppHandle;

#[derive(Clone, Default)]
pub struct Webview;

impl Webview {
    pub fn label(&self) -> &'static str {
        "main"
    }
}

pub struct State<'a, T>(&'a T);

impl<'a, T> Deref for State<'a, T> {
    type Target = T;
    fn deref(&self) -> &Self::Target {
        self.0
    }
}

impl<'a, T> State<'a, T> {
    pub fn inner(&self) -> &'a T {
        self.0
    }
}

pub trait Emitter {
    fn emit<S: Serialize + Clone>(&self, event: &str, payload: S) -> Result<(), String>;
}

pub trait Manager {
    fn state<T: ManagedState + Send + Sync + 'static>(&self) -> State<'_, T>;
}

pub trait ManagedState: Sized {
    fn global() -> &'static Self;
}

static DOWNLOADS: OnceLock<crate::commands::nexus_downloads::Downloads> = OnceLock::new();
static LAST_PROGRESS: Mutex<Option<Value>> = Mutex::new(None);
static LAST_ERROR: Mutex<Option<String>> = Mutex::new(None);
static LAST_COLLECTION_REQUEST: Mutex<Option<String>> = Mutex::new(None);
static LAST_CATEGORY_REDIRECT: Mutex<Option<(Option<String>, String)>> = Mutex::new(None);

impl ManagedState for crate::commands::nexus_downloads::Downloads {
    fn global() -> &'static Self {
        DOWNLOADS.get_or_init(Default::default)
    }
}

impl Emitter for AppHandle {
    fn emit<S: Serialize + Clone>(&self, event: &str, payload: S) -> Result<(), String> {
        if let Ok(value) = serde_json::to_value(&payload) {
            match event {
                "nexus-progress" | "nexus-download" | "mod-backup" => {
                    if let Ok(mut guard) = LAST_PROGRESS.lock() {
                        *guard = Some(value);
                    }
                }
                "nexus-collection-request" => {
                    if let Some(s) = value.as_str() {
                        if let Ok(mut guard) = LAST_COLLECTION_REQUEST.lock() {
                            *guard = Some(s.to_string());
                        }
                    }
                }
                "nexus-error" => {
                    let msg = value
                        .get("message")
                        .and_then(Value::as_str)
                        .or_else(|| value.as_str())
                        .map(str::to_string);
                    if let Some(msg) = msg {
                        if let Ok(mut guard) = LAST_ERROR.lock() {
                            *guard = Some(msg);
                        }
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }
}

impl Manager for AppHandle {
    fn state<T: ManagedState + Send + Sync + 'static>(&self) -> State<'_, T> {
        State(T::global())
    }
}

pub fn app_handle() -> AppHandle {
    AppHandle
}

pub fn downloads() -> &'static crate::commands::nexus_downloads::Downloads {
    use ManagedState as _;
    crate::commands::nexus_downloads::Downloads::global()
}

pub fn last_error() -> Option<String> {
    LAST_ERROR.lock().ok()?.clone()
}

pub fn clear_last_error() {
    if let Ok(mut guard) = LAST_ERROR.lock() {
        *guard = None;
    }
}

/// A collection link still waiting for the page of a game.
pub fn collection_requested() -> bool {
    LAST_COLLECTION_REQUEST.lock().is_ok_and(|request| request.is_some())
}

pub fn take_collection_request() -> Option<String> {
    LAST_COLLECTION_REQUEST.lock().ok()?.take()
}

pub fn request_category_redirect(game_id: Option<&str>, category: &str) {
    if let Ok(mut guard) = LAST_CATEGORY_REDIRECT.lock() {
        *guard = Some((game_id.map(str::to_string), category.to_string()));
    }
}

pub fn take_category_redirect(active_game_id: &str) -> Option<String> {
    let mut guard = LAST_CATEGORY_REDIRECT.lock().ok()?;
    let matches = guard
        .as_ref()
        .is_some_and(|(gid, _)| gid.as_deref().is_none_or(|id| id == active_game_id));
    if matches {
        guard.take().map(|(_, cat)| cat)
    } else {
        None
    }
}
