//! Methods of the service protocol.
use crate::{
    service::{error, preview, Service},
    shortcuts,
};
use peligames_addon_kit::protocol::{RpcError, ServiceCall};
use peligames_gpu_screen_recorder::{
    capture::{self, CaptureOptions},
    capture_runtime, paths,
};
use serde_json::{json, Value};
use std::path::Path;

fn encode(value: Result<impl serde::Serialize, String>) -> Result<Value, RpcError> {
    serde_json::to_value(value.map_err(error)?).map_err(error)
}

/// The profile root is two levels above the folder that the launcher gives to the recorder.
fn configure_profile(component: &Path) -> Result<(), RpcError> {
    if component
        .file_name()
        .is_none_or(|s| s != "GPU-Screen-Recorder")
        || component
            .parent()
            .and_then(|p| p.file_name())
            .is_none_or(|s| s != "components")
    {
        return Err(error("Invalid recorder storage context"));
    }
    paths::configure(
        component
            .parent()
            .unwrap()
            .parent()
            .ok_or_else(|| error("Invalid profile root"))?
            .to_owned(),
    )
    .map_err(error)
}

impl Service {
    pub(crate) fn handle(&self, method: &str, params: Value) -> Result<Value, RpcError> {
        let call: ServiceCall<Value> = serde_json::from_value(params).map_err(error)?;
        configure_profile(&call.host.component_directory)?;
        #[cfg(feature = "native-ui")]
        if matches!(method, "native.view" | "native.action") {
            return crate::native::handle(self, method, call.request);
        }
        let p = call.request;
        let string = |name: &str| p[name].as_str().unwrap_or_default().to_owned();
        match method {
            "session.status" => encode(Ok(self.manager.status())),
            "diagnostics.inspect" => {
                let options = capture::saved_settings(&string("gameKey")).map_err(error)?;
                let runtime = capture_runtime::status().map_err(error)?;
                let settings=options.map(|o|json!({"method":o.method,"replay_seconds":o.replay_seconds,"replay_on_launch":o.replay_on_launch,"format":o.selection.format,"codec":o.selection.codec,"resolution":o.selection.resolution,"fps":o.selection.fps,"rate_control":o.selection.rate_control,"bitrate_kbps":o.selection.bitrate_kbps,"quality_preset":o.selection.quality_preset,"desktop_audio":o.selection.desktop_audio,"microphone":o.selection.microphone,"microphone_noise_reduction":o.selection.microphone_noise_reduction}));
                Ok(
                    json!({"settings":settings,"runtime":{"installed":runtime.installed,"version":runtime.version},"shortcuts":capture::shortcut_preferences().map_err(error)?}),
                )
            }
            "events.poll" => encode(Ok(std::mem::take(&mut *self.events.lock().unwrap()))),
            "settings.read" => {
                self.ensure_bridge().map_err(error)?;
                encode(capture::saved_settings(&string("gameKey")))
            }
            "selection.read" => {
                encode(capture::saved_settings(&string("gameKey")).map(|o| o.map(|o| o.selection)))
            }
            "settings.save" => {
                let options: CaptureOptions =
                    serde_json::from_value(p["options"].clone()).map_err(error)?;
                encode(self.prepare(&options))
            }
            "session.start" => {
                let options: CaptureOptions =
                    serde_json::from_value(p["options"].clone()).map_err(error)?;
                self.prepare(&options).map_err(error)?;
                let replay = p["replay"] == true;
                let manager = self.manager.clone();
                let notify = self.notify();
                self.blocking_job(move || {
                    serde_json::to_value(manager.start(options, replay, notify)?)
                        .map_err(|e| e.to_string())
                })
            }
            "session.action" => self.session_action(&string("action"), |message| message),
            "support.inspect" => encode(capture::support()),
            "encoders.inspect" => encode(capture::encoder_support()),
            "audio.inspect" => encode(capture::audio_sources()),
            "runtime.inspect" => encode(capture_runtime::status()),
            "runtime.remove" => {
                self.jobs.idle()?;
                encode(capture_runtime::remove(|| !self.idle()))
            }
            "runtime.download" => self.download_runtime(),
            "job.inspect" => encode(
                self.jobs
                    .status(p["id"].as_u64().unwrap_or_default())
                    .map_err(|e| e.message),
            ),
            "shortcuts.read" => encode(capture::shortcut_preferences()),
            "shortcuts.save" => {
                let preferences: capture::shortcuts::Preferences =
                    serde_json::from_value(p["preferences"].clone()).map_err(error)?;
                shortcuts::check(&preferences).map_err(|refusal| error(String::from(refusal)))?;
                encode(shortcuts::save(&preferences))
            }
            "storage.inspect" => encode(capture::storage::info()),
            "storage.configure" => encode(
                self.manager
                    .configure_storage(p["directory"].as_str().map(String::from))
                    .map_err(String::from),
            ),
            "clips.list" => encode(capture::clips(&string("gameKey"), &string("gameName"))),
            "clips.folder" => encode(capture::output_folder(
                &string("gameKey"),
                &string("gameName"),
            )),
            "clips.details" => {
                let folder = capture::output_folder(&string("gameKey"), &string("gameName"))
                    .map_err(error)?;
                let details =
                    capture::library::details(&folder, Path::new(&string("path")), self.idle())
                        .map_err(error)?;
                let mut result = serde_json::to_value(&details).map_err(error)?;
                result["preview"] = json!(preview(&details));
                result["thumbnail"] = Value::Null;
                Ok(result)
            }
            "clips.rename" => encode(
                self.manager
                    .rename_clip(
                        &string("gameKey"),
                        &string("gameName"),
                        Path::new(&string("path")),
                        &string("title"),
                    )
                    .map_err(String::from),
            ),
            "clips.validate" => {
                let folder = capture::output_folder(&string("gameKey"), &string("gameName"))
                    .map_err(error)?;
                encode(capture::library::validate_file(
                    &folder,
                    Path::new(&string("path")),
                ))
            }
            _ => Err(RpcError {
                code: -32601,
                message: "Method not found".into(),
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::Profile;

    #[test]
    fn isolated_service_restores_settings_validates_context_and_releases_bridge() {
        let profile = Profile::new();
        let service = Service::new();
        let invoke = |method: &str, request: Value| profile.call(&service, method, request);
        assert_eq!(
            invoke("session.status", Value::Null).unwrap()["phase"],
            "idle"
        );
        let options = json!({"game_key":"fixture/game","game_name":"Fixture","method":"portal","monitor":"","replay_seconds":137,"replay_on_launch":true});
        invoke("settings.save", json!({"options":options})).unwrap();
        let restored = invoke("settings.read", json!({"gameKey":"fixture/game"})).unwrap();
        assert_eq!(restored["replay_seconds"], 137);
        assert_eq!(restored["replay_on_launch"], true);
        assert_eq!(restored["rate_control"], "qp");
        let diagnostic = invoke("diagnostics.inspect", json!({"gameKey":"fixture/game"})).unwrap();
        assert_eq!(diagnostic["settings"]["replay_seconds"], 137);
        assert!(!diagnostic
            .to_string()
            .contains(profile.root.to_str().unwrap()));
        assert!(diagnostic["settings"]["game_executable"].is_null());
        assert!(invoke("settings.read", json!({"gameKey":"other"}))
            .unwrap()
            .is_null());
        assert!(service
            .handle(
                "session.status",
                json!({"host":{"component_directory":"/tmp/invalid"},"request":null})
            )
            .is_err());
        assert!(invoke(
            "shortcuts.save",
            json!({"preferences":{"recording":"F8","replay":"Alt_L+F7","save_replay":"Alt_L+F6"}})
        )
        .is_err());
        let preferences =
            json!({"recording":"Control_L+F9","replay":"","save_replay":"Shift_L+F10"});
        invoke("shortcuts.save", json!({"preferences":preferences})).unwrap();
        assert_eq!(invoke("shortcuts.read", Value::Null).unwrap(), preferences);
        assert!(invoke(
            "clips.validate",
            json!({"gameKey":"fixture/game","gameName":"Fixture","path":"/etc/passwd"})
        )
        .is_err());
        let descriptor = paths::app_path("capture-overlay.json").unwrap();
        assert!(descriptor.exists());
        drop(service);
        assert!(!descriptor.exists());
    }
}
