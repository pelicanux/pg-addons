//! Official Linux release selection for the Mochizuki add-on.
use super::{backend_download::Failure, backend_release};
use peligames_addon_kit::managed::Origin;
use serde::Deserialize;
use std::sync::Arc;

const PAGES: u32 = 5;
const PER_PAGE: usize = 30;
const PAGE_LIMIT: u64 = 8 * 1024 * 1024;

/// One page of the releases of the project, the newest first.
pub fn page_url(page: u32) -> String {
    format!("https://gitlab.com/api/v4/projects/88319462/releases?per_page={PER_PAGE}&page={page}")
}

#[derive(Debug)]
pub struct Asset {
    pub name: String,
    pub url: String,
}

#[derive(Debug)]
pub struct Release {
    pub tag_name: String,
    name: Option<String>,
    description: Option<String>,
    unavailable: bool,
    pub assets: Vec<Asset>,
}

impl Release {
    pub fn linux_assets(&self) -> Vec<(&Asset, &'static str)> {
        let windows = backend_release::windows_release(
            &self.tag_name,
            self.name.as_deref().unwrap_or(""),
            self.description.as_deref().unwrap_or(""),
        );
        self.assets
            .iter()
            .filter_map(|asset| {
                backend_release::linux_bitness(&asset.name, windows).map(|bits| (asset, bits))
            })
            .collect()
    }
    fn compatible(&self) -> bool {
        !self.unavailable && !self.tag_name.trim().is_empty() && !self.linux_assets().is_empty()
    }
}

fn decode(body: &[u8]) -> Result<Vec<Release>, Failure> {
    serde_json::from_slice::<Vec<GitLabRelease>>(body)
        .map(|items| items.into_iter().map(Release::from).collect())
        .map_err(|_| Failure::Releases)
}
#[derive(Deserialize)]
struct GitLabLink {
    name: String,
    url: String,
}
#[derive(Deserialize)]
struct GitLabAssets {
    #[serde(default)]
    links: Vec<GitLabLink>,
}
#[derive(Deserialize)]
struct GitLabRelease {
    tag_name: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    upcoming_release: bool,
    assets: GitLabAssets,
}
impl From<GitLabRelease> for Release {
    fn from(r: GitLabRelease) -> Self {
        Self {
            tag_name: r.tag_name,
            name: r.name,
            description: r.description,
            unavailable: r.upcoming_release,
            // GitLab sources are repository snapshots, not installable release packages.
            // Use each publisher-supplied link directly, including Generic Package URLs.
            assets: r
                .assets
                .links
                .into_iter()
                .map(|a| Asset {
                    name: a.name,
                    url: a.url,
                })
                .collect(),
        }
    }
}

/// Version checks and downloads select the same newest compatible Linux release,
/// including previews. A Windows-only release never replaces a Linux backend.
/// With a `tag` that is still published, that release comes instead.
pub async fn linux_release(origin: &dyn Origin, tag: Option<&str>) -> Result<Release, Failure> {
    let mut newest = None;
    for page in 1..=PAGES {
        let answer = origin.get(&page_url(page), PAGE_LIMIT, Arc::new(|_, _| ()));
        let body = answer.await.map_err(|_| Failure::Network)?.content;
        let releases = decode(&body)?;
        let last = releases.len() < PER_PAGE;
        for release in releases.into_iter().filter(Release::compatible) {
            if tag.is_none_or(|tag| tag == release.tag_name) {
                return safe(release);
            }
            newest.get_or_insert(release);
        }
        if last {
            break;
        }
    }
    safe(newest.ok_or(Failure::Releases)?)
}

/// One HTTPS package for each architecture: nothing has to be guessed.
fn safe(release: Release) -> Result<Release, Failure> {
    let assets = release.linux_assets();
    let secure = assets.iter().all(|(asset, _)| {
        let host = asset.url.strip_prefix("https://");
        host.is_some_and(|rest| !rest.is_empty() && !rest.starts_with('/'))
    });
    let repeated = ["32", "64"]
        .into_iter()
        .any(|bits| assets.iter().filter(|(_, own)| *own == bits).count() > 1);
    if secure && !repeated {
        Ok(release)
    } else {
        Err(Failure::Releases)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn gitlab_mixed_release_uses_package_links_not_source_snapshots() {
        let body = json!([{"tag_name":"v0.0.8.1", "name":"DLSSNR-AMD 0.0.8.1",
        "description":"This release is for Linux and Windows.", "upcoming_release":false,
        "assets":{"sources":[{"format":"tar.gz","url":"https://gitlab.com/source.tar.gz"}],"links":[
            {"name":"DLSSNR-AMD-lang-CJK-0.0.8.1.zip","url":"https://gitlab.com/lang.zip"},
            {"name":"DLSSNR-AMD-Vulkan-Windows-0.0.8.1-preview-x86_64.zip","url":"https://gitlab.com/windows.zip"},
            {"name":"DLSSNR-AMD-Vulkan-Linux-0.0.8.1-x86_64.tar.gz","url":"https://gitlab.com/api/v4/projects/88319462/packages/generic/dlssnr-amd/0.0.8.1/linux64.tar.gz"},
            {"name":"DLSSNR-AMD-Vulkan-Linux-0.0.8.1-i686.tar.gz","url":"https://gitlab.com/linux32.tar.gz"}
        ]}}]);
        let releases = decode(&serde_json::to_vec(&body).unwrap()).unwrap();
        let r = &releases[0];
        assert!(r.compatible());
        assert_eq!(r.tag_name, "v0.0.8.1");
        let assets = r.linux_assets();
        assert_eq!(assets.len(), 2);
        assert_eq!(assets[0].1, "64");
        assert!(assets[0].0.url.contains("/packages/generic/"));
        assert_eq!(assets[1].1, "32");
    }

    #[test]
    fn gitlab_future_windows_and_empty_releases_are_skipped() {
        for (upcoming, name) in [
            (true, "DLSSNR-AMD-Vulkan-Linux-0.0.8.1-x86_64.tar.gz"),
            (false, "DLSSNR-AMD-Vulkan-Windows-0.0.8.1-x86_64.zip"),
        ] {
            let body = json!([{"tag_name":"v0.0.8.1","upcoming_release":upcoming,"assets":{"links":[{"name":name,"url":"https://gitlab.com/file"}]}}]);
            assert!(!decode(&serde_json::to_vec(&body).unwrap()).unwrap()[0].compatible());
        }
        assert!(decode(br#"[]"#).unwrap().is_empty());
        for body in [
            b"<html>Sign in</html>".as_slice(),
            br#"{"message":"404 Project Not Found"}"#,
        ] {
            assert!(decode(body).is_err());
        }
    }
}
