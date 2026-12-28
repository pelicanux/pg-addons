//! The DLL name OptiScaler takes in the game folder, selectable since 0.1.2.
use crate::install_record::InstallRecord;
use std::path::Path;

pub const DEFAULT: &str = "dxgi.dll";
/// The names install.sh accepts in --optiscaler-dll, in its own order.
pub const NAMES: [&str; 7] = [
    DEFAULT,
    "winmm.dll",
    "version.dll",
    "dbghelp.dll",
    "d3d12.dll",
    "wininet.dll",
    "winhttp.dll",
];

pub fn selectable(script: &str) -> bool {
    script.contains("--optiscaler-dll)")
}

pub fn named(name: &str) -> Option<&'static str> {
    NAMES.into_iter().find(|known| *known == name)
}

/// The name this installation uses. Games ship files with these names too, so
/// only the installer's own record identifies it.
pub fn installed(directory: &Path, record: &InstallRecord) -> Option<&'static str> {
    NAMES
        .into_iter()
        .find(|name| record.owns(name) && directory.join(name).is_file())
}

/// Backends without the option always install the default name.
pub fn arguments(script: &str, name: Option<&'static str>) -> Result<Vec<&'static str>, String> {
    match name {
        Some(name) if selectable(script) => Ok(vec!["--optiscaler-dll", name]),
        None | Some(DEFAULT) => Ok(Vec::new()),
        Some(_) => Err(
            "Escolher o nome da DLL do OptiScaler exige o backend Mochizuki 0.1.2 ou mais recente."
                .into(),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn older_backends_only_accept_the_default_name() {
        let current = "--optiscaler-dll) optiscaler_dll=$2; shift 2;;";
        for name in NAMES {
            assert_eq!(
                arguments(current, Some(name)).unwrap(),
                ["--optiscaler-dll", name]
            );
            assert_eq!(
                arguments("old backend", Some(name)).is_ok(),
                name == DEFAULT
            );
        }
        assert!(arguments(current, None).unwrap().is_empty());
        assert!(arguments("old backend", Some(DEFAULT)).unwrap().is_empty());
        assert_eq!(named("../winmm.dll"), None);
    }
}
