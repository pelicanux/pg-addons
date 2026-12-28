use std::path::PathBuf;

pub(super) async fn cache_heroic_cover(source: PathBuf, _name: String) -> Result<PathBuf, String> {
    Ok(source)
}
