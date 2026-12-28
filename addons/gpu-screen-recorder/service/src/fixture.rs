//! Disposable profile for tests. The profile root is fixed once per process, so the tests
//! that need one take turns.
use crate::service::Service;
use peligames_addon_kit::protocol::RpcError;
use serde_json::{json, Value};
use std::{
    path::PathBuf,
    sync::{Mutex, MutexGuard},
};

static TURN: Mutex<()> = Mutex::new(());

pub(crate) struct Profile {
    pub(crate) root: PathBuf,
    _turn: MutexGuard<'static, ()>,
}

impl Profile {
    pub(crate) fn new() -> Self {
        let turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
        let root =
            std::env::temp_dir().join(format!("peli-recorder-service-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("components/GPU-Screen-Recorder")).unwrap();
        // Never the real videos folder of whoever runs the tests.
        std::fs::create_dir_all(root.join("settings")).unwrap();
        std::fs::create_dir_all(root.join("videos")).unwrap();
        std::fs::write(
            root.join("settings/capture-storage.json"),
            json!({"directory": root.join("videos")}).to_string(),
        )
        .unwrap();
        Self { root, _turn: turn }
    }

    pub(crate) fn call(
        &self,
        service: &Service,
        method: &str,
        request: Value,
    ) -> Result<Value, RpcError> {
        service.handle(
            method,
            json!({
                "host": {"component_directory": self.root.join("components/GPU-Screen-Recorder")},
                "request": request,
            }),
        )
    }
}

impl Drop for Profile {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}
