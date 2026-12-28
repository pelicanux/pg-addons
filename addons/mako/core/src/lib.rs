//! MAKO integration, independent of the launcher and its UI engine.
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
};
pub mod failure;
pub mod files;
pub use failure::Failure;
pub mod settings;
pub use settings::Settings;
pub mod flatpak;
pub mod game;
pub mod management;
pub mod mangohud;
pub mod profiles;
mod snapshots;
pub mod support;
pub mod versions;
pub use peligames_mod_config::write_atomic_bytes as write;
pub fn profile_key(key: &str) -> String {
    format!("{:x}", Sha256::digest(key.as_bytes()))
}
pub fn release(backend: &str) -> Result<(&'static str, &'static str, &'static str), String> {
    match backend{
 "mako"=>Ok(("5.0.0","https://github.com/eugeniosegala/MAKO/releases/download/render-v5.0.0/MAKO-Renderer-v5.0.0-linux.tar.xz","c59eda9681aab614474fc74a99194fe6445190fcea500eed89367e09b299fb9f")),
 _=>Err("Unknown frame generation component".into())}
}
pub fn dll_valid(path: &Path) -> bool {
    let mut b = [0; 2];
    fs::File::open(path)
        .and_then(|mut f| f.read_exact(&mut b))
        .is_ok()
        && b == *b"MZ"
}
/// Whether this is a file the Lossless Scaling models can load.
pub fn lossless_dll(path: &Path) -> bool {
    path.is_absolute()
        && path
            .file_name()
            .is_some_and(|name| name.to_string_lossy().eq_ignore_ascii_case("Lossless.dll"))
        && dll_valid(path)
}
/// The DLL of a Lossless Scaling installed by Steam in one of these libraries.
pub fn find_lossless_dll(libraries: &[PathBuf]) -> Option<PathBuf> {
    libraries
        .iter()
        .map(|library| library.join("steamapps/common/Lossless Scaling/Lossless.dll"))
        .find(|path| lossless_dll(path))
}
pub fn validate_runtime_at(path: &Path, backend: &str) -> Result<(), String> {
    release(backend)?;
    files::check_directory(path)?;
    let files = &[
        "bin/mako-launch",
        "bin/mako-cli",
        "lib/libmako-render.so",
        "lib32/libmako-render.so",
        "share/mako-render/vulkan/implicit_layer.d/VkLayer_MAKO_render.json",
    ];
    for f in files {
        let p = path.join(f);
        if !p.is_file() || p.is_symlink() {
            return Err(Failure::RuntimeMissing.into());
        }
    }
    Ok(())
}
pub mod origin;
pub mod removal;
#[cfg(test)]
mod test_support;
#[cfg(test)]
mod tests;
