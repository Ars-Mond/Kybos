//! The newest published release of Kybos itself, read from the GitHub releases API.

use kybos_core::Version;

use crate::client::ReleaseClient;
use crate::error::RemoteError;

/// GitHub API address of the newest Kybos release that is neither a draft nor a pre-release.
pub const LATEST_APP_RELEASE_URL: &str =
    "https://api.github.com/repos/Ars-Mond/Kybos/releases/latest";

/// A published release of Kybos.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppRelease {
    /// Version from the release tag, without its `v` prefix.
    pub version: Version,
    /// Web page of the release, where its installers are listed.
    pub url: String,
}

impl ReleaseClient {
    /// Fetches the newest published release of Kybos.
    ///
    /// # Errors
    ///
    /// Returns [`RemoteError::Http`] if the request fails and [`RemoteError::Response`] if the answer does not describe a release.
    pub fn latest_app_release(&self) -> Result<AppRelease, RemoteError> {
        let url = LATEST_APP_RELEASE_URL;
        let body = self
            .agent()
            .get(url)
            .header("Accept", "application/vnd.github+json")
            .call()
            .map_err(|e| RemoteError::http(url, e))?
            .body_mut()
            .read_to_string()
            .map_err(|e| RemoteError::http(url, e))?;
        parse_app_release(&body).map_err(|message| RemoteError::Response {
            url: url.to_owned(),
            message,
        })
    }
}

/// Reads a release from a JSON answer of the GitHub releases API.
///
/// Only `tag_name`, a version such as `v0.2.0`, and `html_url` are read.
///
/// # Errors
///
/// Returns a description of the problem if the document is not JSON, lacks one of the two fields or has a tag that is not a version.
pub fn parse_app_release(json: &str) -> Result<AppRelease, String> {
    let document: serde_json::Value =
        serde_json::from_str(json).map_err(|e| format!("not a JSON document: {e}"))?;
    let field = |name: &str| {
        document
            .get(name)
            .and_then(serde_json::Value::as_str)
            .ok_or_else(|| format!("no {name} in the release"))
    };
    let tag = field("tag_name")?;
    let version = tag
        .strip_prefix('v')
        .unwrap_or(tag)
        .parse()
        .map_err(|_| format!("tag {tag:?} is not a version"))?;
    Ok(AppRelease {
        version,
        url: field("html_url")?.to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_version_and_page_of_a_release() {
        let json = r#"{
            "url": "https://api.github.com/repos/Ars-Mond/Kybos/releases/1",
            "html_url": "https://github.com/Ars-Mond/Kybos/releases/tag/v0.3.1",
            "tag_name": "v0.3.1",
            "name": "Kybos v0.3.1",
            "draft": false,
            "assets": []
        }"#;
        let release = parse_app_release(json).unwrap();
        assert_eq!(release.version, Version::new(0, 3, 1));
        assert_eq!(
            release.url,
            "https://github.com/Ars-Mond/Kybos/releases/tag/v0.3.1"
        );
    }

    #[test]
    fn accepts_a_tag_without_the_prefix() {
        let json = r#"{"tag_name": "1.0.0", "html_url": "https://example.org/1.0.0"}"#;
        assert_eq!(
            parse_app_release(json).unwrap().version,
            Version::new(1, 0, 0)
        );
    }

    #[test]
    fn rejects_answers_that_are_not_releases() {
        for json in [
            "<html>rate limited</html>",
            r#"{"message": "Not Found"}"#,
            r#"{"tag_name": "v0.3.1"}"#,
            r#"{"tag_name": "nightly", "html_url": "https://example.org"}"#,
        ] {
            assert!(parse_app_release(json).is_err(), "{json}");
        }
    }
}
