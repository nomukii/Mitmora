//! Explicit update checks for the GitHub releases of the desktop application.

use mitmora_plugin_api::Version;
use mitmora_plugins::{PluginFetchRequest, PluginFetcher};
use serde::Deserialize;

use crate::ServiceError;

/// Official project website.
pub const PROJECT_URL: &str = "https://github.com/nomukii/Mitmora";

/// GitHub's endpoint that excludes drafts and pre-releases.
pub(crate) const LATEST_RELEASE: &str =
    "https://api.github.com/repos/nomukii/Mitmora/releases/latest";

/// Result of an application update check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ApplicationUpdate {
    /// There is no published stable release.
    NoRelease,
    /// The installed version is at least as new as the release.
    UpToDate,
    /// A newer stable version is available on GitHub.
    Available {
        /// The published version.
        version: String,
        /// A project-owned page with release notes and downloads.
        url: String,
    },
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    draft: bool,
    prerelease: bool,
}

/// Asks GitHub for the latest stable release and compares it with `current`. Blocking.
pub(crate) fn check(
    fetcher: &impl PluginFetcher,
    current: &str,
) -> Result<ApplicationUpdate, ServiceError> {
    let headers = [
        ("Accept", "application/vnd.github+json"),
        ("X-GitHub-Api-Version", "2022-11-28"),
    ];
    let response = fetcher
        .fetch(PluginFetchRequest {
            url: LATEST_RELEASE.to_owned(),
            method: "GET".to_owned(),
            headers: headers
                .iter()
                .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
                .collect(),
            body: None,
        })
        .map_err(|_| ServiceError::new("update_network", "Cannot reach GitHub"))?;
    interpret_release(current, response.status, &response.body)
}

pub(crate) fn interpret_release(
    current: &str,
    status: u16,
    body: &str,
) -> Result<ApplicationUpdate, ServiceError> {
    match status {
        404 => return Ok(ApplicationUpdate::NoRelease),
        403 | 429 => {
            return Err(ServiceError::new(
                "update_rate_limit",
                "GitHub denied or rate-limited the update check",
            ));
        }
        200 => {}
        _ => {
            return Err(ServiceError::new(
                "update_response",
                format!("GitHub returned HTTP {status}"),
            ));
        }
    }
    let invalid_version =
        |_| ServiceError::new("update_version", "Cannot interpret the release version");
    let release: Release = serde_json::from_str(body)
        .map_err(|_| ServiceError::new("update_response", "Invalid GitHub release metadata"))?;
    let tag = &release.tag_name;
    let version = Version::parse(tag.strip_prefix('v').unwrap_or(tag)).map_err(invalid_version)?;
    if release.draft || release.prerelease || !version.pre.is_empty() {
        return Ok(ApplicationUpdate::NoRelease);
    }
    let current = Version::parse(current).map_err(invalid_version)?;
    if version.cmp_precedence(&current).is_gt() {
        Ok(ApplicationUpdate::Available {
            version: version.to_string(),
            url: format!("{PROJECT_URL}/releases/tag/{tag}"),
        })
    } else {
        Ok(ApplicationUpdate::UpToDate)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distinguishes_newer_stable_versions_from_empty_or_pre_release() {
        assert_eq!(
            interpret_release("1.0.0", 404, "").unwrap(),
            ApplicationUpdate::NoRelease
        );
        let release = r#"{"tag_name":"v1.10.0","draft":false,"prerelease":false,"html_url":"https://untrusted.invalid"}"#;
        assert_eq!(
            interpret_release("1.9.0", 200, release).unwrap(),
            ApplicationUpdate::Available {
                version: "1.10.0".into(),
                url: format!("{PROJECT_URL}/releases/tag/v1.10.0"),
            }
        );
        assert_eq!(
            interpret_release("1.10.0", 200, release).unwrap(),
            ApplicationUpdate::UpToDate
        );
        assert_eq!(
            interpret_release("2.0.0", 200, release).unwrap(),
            ApplicationUpdate::UpToDate
        );
        let preview = r#"{"tag_name":"v2.0.0-rc.1","draft":false,"prerelease":true}"#;
        assert_eq!(
            interpret_release("1.0.0", 200, preview).unwrap(),
            ApplicationUpdate::NoRelease
        );
        assert_eq!(
            interpret_release("1.0.0", 429, "").unwrap_err().code,
            "update_rate_limit"
        );
    }
}
