//! Hand Nexus file pages to the host desktop's default browser.
pub(super) fn open(url: &str) -> Result<(), String> {
    if !url.starts_with("https://www.nexusmods.com/")
        || url.len() > 2048
        || url.chars().any(char::is_whitespace)
        || url.chars().any(char::is_control)
    {
        return Err("Endereço do Nexus Mods inválido.".into());
    }
    crate::nxm_ipc::open_external_url(url)
}
