//! Looks up, in the background, the names and versions missing from installed mods.
use super::{api::GameView, Service};
use std::time::Duration;
use tokio::task::JoinHandle;

/// Names inside the packages are read at once; only the site can take longer.
const LOCAL_WAIT: Duration = Duration::from_millis(150);

#[derive(Default)]
pub(crate) struct LabelRefresh {
    /// Game and mods already looked up, so a mod without an answer is asked for once.
    asked: Option<(String, Vec<String>)>,
    task: Option<JoinHandle<()>>,
}

impl LabelRefresh {
    /// The page has to be read again when the lookup ends.
    pub(super) fn working(&self) -> bool {
        self.task.is_some()
    }
}

impl Service {
    /// Returns whether the library may have new names since `game` was read.
    pub(super) fn refresh_labels(&mut self, game: &GameView) -> bool {
        let pending: Vec<String> =
            game.mods.iter().filter(|item| item.incomplete_label).map(|item| item.id.clone()).collect();
        let labels = &mut self.state.labels;
        let asked = (game.id.clone(), pending);
        if labels.task.is_none() && !asked.1.is_empty() && labels.asked.as_ref() != Some(&asked) {
            let id = game.id.clone();
            labels.task = Some(self.rt.spawn(async move {
                // The file name stays visible when there is no answer.
                let _ = super::api::refresh_mod_labels(&id).await;
            }));
            labels.asked = Some(asked);
        }
        let Some(task) = &mut labels.task else { return false };
        let finished = self.rt.block_on(async { tokio::time::timeout(LOCAL_WAIT, task).await.is_ok() });
        if finished {
            labels.task = None;
        }
        finished
    }
}
