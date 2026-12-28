//! Convert the backend's installation output into the launch profile it requires.
use std::{
    fs::File,
    io::{Read, Seek, SeekFrom},
    path::Path,
};

pub(super) fn bits(executable: &Path) -> Option<&'static str> {
    let mut file = File::open(executable).ok()?;
    let mut dos = [0; 64];
    file.read_exact(&mut dos).ok()?;
    if &dos[..2] != b"MZ" {
        return None;
    }
    let offset = u32::from_le_bytes(dos[60..64].try_into().ok()?);
    file.seek(SeekFrom::Start(offset.into())).ok()?;
    let mut pe = [0; 6];
    file.read_exact(&mut pe).ok()?;
    match &pe {
        b"PE\0\0\x4c\x01" => Some("32"),
        b"PE\0\0\x64\x86" => Some("64"),
        _ => None,
    }
}

pub(super) fn options(output: &str, route: &str) -> String {
    // Backends up to 0.1.1 also print a line that keeps every network's int4
    // layers available in game. The sentence before it names different networks
    // in each version.
    let mut lines = output.lines().map(str::trim);
    let alternative = lines.find(|line| line.contains(", use this line instead ("));
    if alternative.is_some() {
        if let Some(line) = lines.next().filter(|line| {
            line.ends_with("%command%")
                && line
                    .split_whitespace()
                    .any(|part| part.starts_with("VK_INSTANCE_LAYERS="))
                && line.contains("VK_LAYER_DLSSNR_int4")
        }) {
            return line.into();
        }
    }
    if let Some(line) = output.lines().find_map(|line| {
        line.trim()
            .strip_prefix("Steam launch options:")
            .map(str::trim)
            .filter(|line| line.ends_with("%command%"))
    }) {
        return line.into();
    }
    let overrides = match route {
        "vulkan" | "dx9" => "winevulkan=n,b;vulkan-1=n,b",
        _ => "dxgi=n,b",
    };
    format!("WINEDLLOVERRIDES=\"{overrides}\" %command%")
}

#[cfg(test)]
mod tests {
    use super::*;

    const PRINTED: &str = "WINEDLLOVERRIDES=\"dxgi=n,b\" %command%";
    const INT4: &str =
        "VK_INSTANCE_LAYERS=VK_LAYER_DLSSNR_int4 WINEDLLOVERRIDES=\"dxgi=n,b\" %command%";

    #[test]
    fn the_int4_line_is_found_in_every_generation() {
        for header in [
            "To use CC_SILVER_AARDWOLD_INT4_MIXED in game",
            "For CC_SILVER_AARDWOLD_OPTIMIZED with its int4 layers in game",
            "For CC_SILVER_AARDWOLD_OPTIMIZED's int4 levels and CC_SMALL_FP8_OPTIMIZED's Ultra Performance in game",
        ] {
            let output = |line| {
                format!("Steam launch options:  {PRINTED}\n{header}, use this line instead (every network can be switched to):\n                 {line}\n")
            };
            assert_eq!(options(&output(INT4), "reshade"), INT4, "{header}");
            assert_eq!(options(&output("rm -rf %command%"), "reshade"), PRINTED);
        }
    }

    #[test]
    fn the_chosen_loader_name_reaches_the_launch_line() {
        let line = "WINEDLLOVERRIDES=\"winmm=n,b;vulkan-1=n,b\" %command%";
        assert_eq!(
            options(&format!("Steam launch options:  {line}\n"), "optiscaler"),
            line
        );
        assert_eq!(options("", "optiscaler"), PRINTED);
    }
}
