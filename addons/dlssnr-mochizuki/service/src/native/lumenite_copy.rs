//! The saved LumeniteFX download: how much it takes and how to delete it.
use super::{error, row_with_hint, Control, RpcError, Text};
use peligames_dlssnr_mochizuki::lumenite_cache::LumeniteCache;
use std::path::Path;

pub(super) const REMOVE: &str = "runtime.lumenite.remove";

pub(super) fn control(t: &Text, root: &Path, enabled: bool) -> Control {
    let size = LumeniteCache::new(root).size();
    let hint = match size {
        Some(bytes) => format!(
            "{:.1} MB · {}",
            bytes as f64 / 1_000_000.,
            t.get("lumenite_copy_hint")
        ),
        None => t.get("lumenite_copy_empty"),
    };
    row_with_hint(
        t.get("lumenite_copy"),
        hint,
        vec![Control::LabeledButton {
            id: REMOVE.into(),
            label: t.get("delete_copy"),
            icon: "hub-trash".into(),
            enabled: enabled && size.is_some(),
            danger: true,
            quiet: true,
            stretch: false,
            confirmation: Some(t.get("lumenite_copy_confirm")),
        }],
    )
}

pub(super) fn remove(root: &Path) -> Result<(), RpcError> {
    LumeniteCache::new(root).remove().map_err(error)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn button(control: &Control) -> (bool, &str) {
        let Control::SettingRow { controls, hint, .. } = control else {
            panic!("expected a row");
        };
        let Control::LabeledButton { enabled, .. } = &controls[0] else {
            panic!("expected a button");
        };
        (*enabled, hint)
    }

    #[test]
    fn the_copy_can_be_deleted_only_while_it_exists() {
        let root = std::env::temp_dir().join(format!(
            "peligames-mochi-lumenite-row-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("lumenite")).unwrap();
        let t = Text::new("en");
        let empty = control(&t, &root, true);
        assert_eq!(
            button(&empty),
            (false, t.get("lumenite_copy_empty").as_str())
        );

        std::fs::write(root.join("lumenite/LumeniteFX.zip"), [0; 1_500_000]).unwrap();
        let saved = control(&t, &root, true);
        assert!(button(&saved).0 && button(&saved).1.starts_with("1.5 MB"));
        assert!(!button(&control(&t, &root, false)).0);
        remove(&root).unwrap();
        assert!(!button(&control(&t, &root, true)).0);
        std::fs::remove_dir_all(root).unwrap();
    }
}
