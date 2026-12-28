//! Packs the game's logs for a bug report into the add-on's folder.
use super::{error, row_with_hint, text, Context, Control, Game, RpcError, Service, Text, Value};
use peligames_dlssnr_mochizuki::support_logs;
use serde_json::json;
use std::path::{Path, PathBuf};

pub(super) const COLLECT: &str = "game.logs.collect";

pub(super) fn controls(t: &Text, root: &Path, game: &Game, enabled: bool) -> Vec<Control> {
    if !game.inspection.logs || !game.installed() {
        return Vec::new();
    }
    let mut actions = vec![Control::LabeledButton {
        id: COLLECT.into(),
        label: t.get("collect_logs"),
        icon: "download".into(),
        enabled,
        danger: false,
        quiet: false,
        stretch: false,
        confirmation: None,
    }];
    let folder = support_logs::folder(root);
    if folder.is_dir() {
        actions.push(Control::FolderButton {
            label: t.get("open"),
            path: folder,
        });
    }
    let mut controls = vec![row_with_hint(
        t.get("support_logs"),
        t.get("support_logs_hint"),
        actions,
    )];
    if let Some(archive) = &game.draft.logs {
        controls.push(text(
            t.get("logs_saved"),
            archive.to_string_lossy().into_owned(),
        ));
    }
    controls
}

pub(super) fn collect(
    service: &Service,
    root: PathBuf,
    context: &Context,
    game: Game,
    directory: &Path,
) -> Result<Value, RpcError> {
    if !game.inspection.logs || !game.installed() {
        return Err(error("Invalid DLSSNR game action"));
    }
    let directory = directory.to_owned();
    let name = context.game_name.clone().unwrap_or_else(|| {
        directory
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned()
    });
    let app_id = context.app_id.clone();
    let drafts = service.native.games.clone();
    let job = service.jobs.start(&service.runtime, move |_| async move {
        tokio::task::spawn_blocking(move || {
            let archive = support_logs::collect(
                &root,
                &support_logs::Game {
                    directory: &directory,
                    bits: &game.inspection.bits,
                    name: &name,
                    app_id: app_id.as_deref(),
                },
            )
            .map_err(super::super::bounded)?;
            let mut draft = game.draft;
            draft.logs = Some(archive);
            drafts
                .lock()
                .map_err(|_| "DLSSNR state unavailable")?
                .insert(directory, draft);
            Ok(Value::Null)
        })
        .await
        .map_err(|error| error.to_string())?
    })?;
    Ok(json!({"job": job}))
}
