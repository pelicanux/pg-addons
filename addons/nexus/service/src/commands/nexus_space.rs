//! Bounds for mod packages: the free disk space, not a fixed size.
use std::path::Path;

/// Voice and texture packs bring tens of thousands of loose files.
pub(super) const MAX_ENTRIES: usize = 200_000;
/// Left free so the game and the system keep working.
const RESERVE: u64 = 1024 * 1024 * 1024;

/// Bytes a mod may still use on the disk of `folder` (or of its closest existing parent).
pub(super) fn available(folder: &Path) -> Result<u64, String> {
    use std::os::unix::ffi::OsStrExt;
    let existing = folder.ancestors().find(|path| path.is_dir()).ok_or("Pasta de mods indisponível.")?;
    let path = std::ffi::CString::new(existing.as_os_str().as_bytes()).map_err(|_| "Caminho inválido.")?;
    let mut stats: libc::statvfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statvfs(path.as_ptr(), &mut stats) } != 0 {
        return Err(format!("Não foi possível consultar o espaço livre: {}", std::io::Error::last_os_error()));
    }
    Ok((stats.f_bavail as u64).saturating_mul(stats.f_frsize as u64).saturating_sub(RESERVE))
}

pub(super) fn ensure(folder: &Path, needed: u64) -> Result<(), String> {
    check(needed, available(folder)?)
}

fn check(needed: u64, available: u64) -> Result<(), String> {
    if needed <= available { return Ok(()); }
    Err(format!("Espaço insuficiente no disco: este mod precisa de {} e há {} disponíveis. Libere espaço e tente de novo.", size(needed), size(available)))
}

fn size(bytes: u64) -> String {
    format!("{:.1} GB", bytes as f64 / 1e9).replace('.', ",")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn large_mods_are_bounded_by_the_disk_only() {
        assert!(check(5_000_000_000, 6_000_000_000).is_ok());
        assert_eq!(check(5_000_000_000, 1_500_000_000).unwrap_err(),
            "Espaço insuficiente no disco: este mod precisa de 5,0 GB e há 1,5 GB disponíveis. Libere espaço e tente de novo.");
        let missing = std::env::temp_dir().join("peligames-missing/folder");
        assert!(ensure(&missing, 0).is_ok());
        assert!(ensure(&missing, u64::MAX).is_err());
    }
}
