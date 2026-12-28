use crate::{
    install_record::{self, InstallRecord},
    optiscaler_loader,
};

#[derive(serde::Serialize, Clone, Debug)]
pub struct GameInstallationDetails {
    pub status: String,
    pub installed_dll: Option<String>,
    pub dlssnr_installed: bool,
}

pub fn details_in_directory(dir: &std::path::Path) -> GameInstallationDetails {
    let has = |names: &[&str]| names.iter().any(|name| dir.join(name).is_file());
    // Proxy DLL names alone are not evidence: games, DXVK and other tools ship them too.
    let record = InstallRecord::read(dir);
    let plugin = dir.join("OptiScaler/plugins/dlssnr-amd.asi").is_file();
    let optiscaler = plugin
        || has(&[
            "OptiScaler.dll",
            "OptiScaler.ini",
            "dlssnr_core.dll",
            "nvngx.dll_dlssnr.dll",
            "nvngx_dlssnr.dll",
        ]);
    let addon = has(&["dlssnr_amd.addon64", "dlssnr_amd.addon32"]);
    let manifest = dir.join(install_record::FILE).is_file()
        && crate::neural_models::find(&dir.join("dlssnr-amd"), crate::neural_models::ORIGINAL)
            .is_some();
    let proxy_names = [
        "vulkan-1.dll",
        "winevulkan.dll",
        "dxgi.dll",
        "d3d9.dll",
        "winmm.dll",
        "version.dll",
        "d3d12.dll",
        "d3d11.dll",
        "dinput8.dll",
        "ReShade64.dll",
        "ReShade32.dll",
        "OptiScaler.dll",
    ];
    // Prefer the loader recorded by the installer over similarly named original game DLLs.
    // The OptiScaler route also places a vulkan-1.dll, which is not its loader.
    let proxy = optiscaler
        .then(|| optiscaler_loader::installed(dir, &record))
        .flatten()
        .or_else(|| {
            proxy_names
                .into_iter()
                .find(|name| dir.join(name).is_file() && record.owns(name))
        })
        .or_else(|| {
            proxy_names
                .into_iter()
                .find(|name| dir.join(name).is_file())
        });
    let status = if proxy.is_none() || !(optiscaler || addon || manifest) {
        "Não Instalado"
    } else if optiscaler {
        "OptiScaler"
    } else if matches!(proxy, Some("vulkan-1.dll" | "winevulkan.dll")) {
        "Vulkan/DX9"
    } else {
        "ReShade"
    };
    let installed_dll = if status == "Não Instalado" {
        None
    } else {
        proxy.map(str::to_string)
    };
    let dlssnr_installed = proxy.is_some()
        && (plugin
            || addon
            || manifest
            || has(&[
                "dlssnr_core.dll",
                "nvngx.dll_dlssnr.dll",
                "nvngx_dlssnr.dll",
            ]));
    GameInstallationDetails {
        status: status.to_string(),
        installed_dll,
        dlssnr_installed,
    }
}

pub fn installed_directory(directory: &std::path::Path) -> Option<std::path::PathBuf> {
    (details_in_directory(directory).status != "Não Instalado").then(|| directory.to_path_buf())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn details(files: &[&str], record: &str) -> GameInstallationDetails {
        let root =
            std::env::temp_dir().join(format!("peligames-mochi-detect-{}", uuid::Uuid::new_v4()));
        for file in files {
            let path = root.join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, b"fixture").unwrap();
        }
        fs::write(root.join(install_record::FILE), record).unwrap();
        let details = details_in_directory(&root);
        fs::remove_dir_all(root).unwrap();
        details
    }

    #[test]
    fn optiscaler_reports_the_loader_in_both_record_formats() {
        let plugin = "OptiScaler/plugins/dlssnr-amd.asi";
        for (loader, record) in [
            (
                "dxgi.dll",
                "dxgi.dll\nOptiScaler.ini\nOptiScaler/\nvulkan-1.dll\n",
            ),
            ("dxgi.dll", "F dxgi.dll\nF OptiScaler.ini\nF vulkan-1.dll\n"),
            (
                "winhttp.dll",
                "F winhttp.dll\nF OptiScaler.ini\nF vulkan-1.dll\n",
            ),
        ] {
            // The game may ship other DLLs with loader names of its own.
            let files = [
                loader,
                "OptiScaler.ini",
                plugin,
                "vulkan-1.dll",
                "dbghelp.dll",
            ];
            let details = details(&files, record);
            assert_eq!(details.status, "OptiScaler");
            assert_eq!(details.installed_dll.as_deref(), Some(loader));
            assert!(details.dlssnr_installed);
        }
    }

    #[test]
    fn reshade_ignores_a_vulkan_loader_of_the_game() {
        for record in [
            "dxgi.dll\ndlssnr_amd.addon64\n",
            "F dxgi.dll\nF dlssnr_amd.addon64\n",
        ] {
            let details = details(&["dxgi.dll", "dlssnr_amd.addon64", "vulkan-1.dll"], record);
            assert_eq!(details.status, "ReShade");
            assert_eq!(details.installed_dll.as_deref(), Some("dxgi.dll"));
        }
    }
}
