//! Profiles saved for Flatpak launchers by older versions. New ones are refused, because those
//! launchers open their games without the add-on. Native MAKO binaries must never wrap a sandbox.
use std::path::Path;

const LAYERS: &str = "/usr/lib/extensions/vulkan/makorender/share/vulkan/implicit_layer.d";

pub fn wrapper(config: &Path) -> String {
    // The same script runs inside Steam's sandbox, or adds per-invocation flags to a
    // fully closed external Flatpak launcher. Never invoke host mako-launch here.
    let environment = [
        ("MAKO_CONFIG", config.to_string_lossy().into_owned()),
        ("MAKO_PROFILE", "PeliGames".into()),
        ("ENABLE_MAKO", "1".into()),
        ("DISABLE_MAKO", "0".into()),
        ("DISABLE_LSFG", "1".into()),
        ("DISABLE_LSFGVK", "1".into()),
        ("DISABLE_GAMESCOPE_WSI", "1".into()),
        ("DISABLE_VKBASALT", "1".into()),
        ("MAKO_DISABLE_HDR_EXPOSURE", "1".into()),
        ("VK_IMPLICIT_LAYER_PATH", LAYERS.into()),
    ];
    let mut script = "#!/bin/sh\n# PeliGames MAKO profile for a prepared Flatpak sandbox.\nunset MAKO_ENV ENABLE_GAMESCOPE_WSI ENABLE_VKBASALT DXVK_HDR VK_ADD_IMPLICIT_LAYER_PATH\n".to_string();
    for (key, value) in &environment {
        script.push_str(&format!("export {key}={}\n", crate::profiles::quote(value)));
    }
    script.push_str("case \"$1\" in flatpak|*/flatpak) program=$1; shift; if [ \"$1\" != run ]; then echo 'MAKO requires flatpak run' >&2; exit 2; fi; shift\nexec \"$program\" run ");
    for (key, value) in &environment {
        script.push_str(&format!(
            "{} ",
            crate::profiles::quote(&format!("--env={key}={value}"))
        ));
    }
    for key in [
        "MAKO_ENV",
        "ENABLE_GAMESCOPE_WSI",
        "ENABLE_VKBASALT",
        "DXVK_HDR",
        "VK_ADD_IMPLICIT_LAYER_PATH",
    ] {
        script.push_str(&format!("--unset-env={key} "));
    }
    script.push_str("\"$@\";;\n*) exec \"$@\";;\nesac\n");
    script
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::RetryOutput;
    use std::{fs, process::Command};
    #[test]
    fn sandbox_wrapper_forwards_paths_and_arguments_without_using_host_layers() {
        use std::os::unix::fs::PermissionsExt;
        let root =
            std::env::temp_dir().join(format!("peligames-mako-sandbox-{}", uuid::Uuid::new_v4()));
        fs::create_dir(&root).unwrap();
        let path = root.join("profile.sh");
        let config = root.join("config with ' quote.toml");
        fs::write(&path, wrapper(&config)).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
        let output=Command::new(&path).args(["/usr/bin/python3","-c","import os,sys,json; print(json.dumps([sys.argv[1:],os.environ['MAKO_CONFIG'],os.environ['VK_IMPLICIT_LAYER_PATH']]))","arg with spaces","$(not-a-command)"]).output_retrying();
        assert!(output.status.success());
        let data: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(
            data[0],
            serde_json::json!(["arg with spaces", "$(not-a-command)"])
        );
        assert_eq!(data[1], config.to_string_lossy().as_ref());
        assert_eq!(data[2], LAYERS);
        let fake = root.join("flatpak");
        fs::write(&fake, b"#!/bin/sh\nprintf '%s\\n' \"$@\"\n").unwrap();
        fs::set_permissions(&fake, fs::Permissions::from_mode(0o700)).unwrap();
        let output = Command::new(&path)
            .arg(fake)
            .args(["run", "com.valvesoftware.Steam", "arg with spaces"])
            .output_retrying();
        assert!(output.status.success());
        let output = String::from_utf8(output.stdout).unwrap();
        assert!(output
            .lines()
            .any(|l| l == format!("--env=MAKO_CONFIG={}", config.display())));
        assert!(output.lines().any(|l| l == "--unset-env=MAKO_ENV"));
        assert!(output.ends_with("com.valvesoftware.Steam\narg with spaces\n"));
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn sandbox_wrapper_does_not_reference_host_runtime() {
        let text = wrapper(Path::new("/home/test/config with ' quote.toml"));
        assert!(!text.contains("mako-launch"));
        assert!(text.contains("VK_IMPLICIT_LAYER_PATH"));
        assert!(text.contains("--unset-env=MAKO_ENV"));
        assert!(!text.contains("flatpak override"));
    }
}
