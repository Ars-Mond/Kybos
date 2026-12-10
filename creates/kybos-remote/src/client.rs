use std::collections::HashMap;
use std::time::Duration;

use kybos_core::{Release, Series};

use crate::error::RemoteError;
use crate::index::{parse_index, releases_from_index, series_from_index};

/// Root of the official release index.
pub const DEFAULT_BASE_URL: &str = "https://download.blender.org/release/";

/// Client for the release index.
///
/// Requests are blocking; call them from a worker thread.
#[derive(Clone)]
pub struct ReleaseClient {
    agent: ureq::Agent,
    base_url: String,
}

impl ReleaseClient {
    /// Creates a client for the official index.
    #[must_use]
    pub fn new() -> Self {
        Self::with_base_url(DEFAULT_BASE_URL)
    }

    /// Creates a client for a mirror; `base_url` is the folder that holds the `Blender<series>/` folders.
    #[must_use]
    pub fn with_base_url(base_url: &str) -> Self {
        let config = ureq::Agent::config_builder()
            .user_agent(concat!("Kybos/", env!("CARGO_PKG_VERSION")))
            .timeout_connect(Some(Duration::from_secs(15)))
            .timeout_recv_response(Some(Duration::from_secs(30)))
            .build();
        let mut base_url = base_url.to_owned();
        if !base_url.ends_with('/') {
            base_url.push('/');
        }
        Self {
            agent: config.into(),
            base_url,
        }
    }

    pub(crate) fn agent(&self) -> &ureq::Agent {
        &self.agent
    }

    /// URL of the listing of a series.
    #[must_use]
    pub fn series_url(&self, series: Series) -> String {
        format!("{}Blender{series}/", self.base_url)
    }

    /// Fetches a text document.
    fn get_text(&self, url: &str) -> Result<String, RemoteError> {
        self.agent
            .get(url)
            .call()
            .map_err(|e| RemoteError::http(url, e))?
            .body_mut()
            .read_to_string()
            .map_err(|e| RemoteError::http(url, e))
    }

    /// Lists the published series, newest first.
    ///
    /// # Errors
    ///
    /// Returns [`RemoteError::Http`] if the index cannot be fetched.
    pub fn series(&self) -> Result<Vec<Series>, RemoteError> {
        let html = self.get_text(&self.base_url)?;
        Ok(series_from_index(&parse_index(&html)))
    }

    /// Lists the releases of a series with their archives, newest first.
    ///
    /// # Errors
    ///
    /// Returns [`RemoteError::Http`] if the listing cannot be fetched.
    pub fn releases(&self, series: Series) -> Result<Vec<Release>, RemoteError> {
        let url = self.series_url(series);
        let html = self.get_text(&url)?;
        Ok(releases_from_index(&parse_index(&html), &url))
    }

    /// Fetches a checksum list and maps file names to lowercase SHA-256 digests.
    ///
    /// # Errors
    ///
    /// Returns [`RemoteError::Http`] if the list cannot be fetched.
    pub fn checksums(&self, url: &str) -> Result<HashMap<String, String>, RemoteError> {
        Ok(parse_checksums(&self.get_text(url)?))
    }
}

impl Default for ReleaseClient {
    fn default() -> Self {
        Self::new()
    }
}

/// Parses a `sha256sum`-style list: `<hex digest>  <file name>` per line, optionally with `*` before binary file names.
#[must_use]
pub fn parse_checksums(text: &str) -> HashMap<String, String> {
    text.lines()
        .filter_map(|line| {
            let (digest, name) = line.trim().split_once(char::is_whitespace)?;
            let name = name.trim().trim_start_matches('*');
            let valid = digest.len() == 64 && digest.bytes().all(|b| b.is_ascii_hexdigit());
            (valid && !name.is_empty()).then(|| (name.to_owned(), digest.to_ascii_lowercase()))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_checksum_lists() {
        let text = "955E17301e635610918b24b71c3f4f0f3fc7c60fcfa202656249360747bf48e5  blender-4.2.9-macos-arm64.dmg\n\
                    223cd22afc5cab3f8cb43006574f1c962ff9bb9e07418c3f4f2542b7c34899cb *blender-4.2.9-windows-x64.zip\n\
                    garbage line\n";
        let sums = parse_checksums(text);
        assert_eq!(sums.len(), 2);
        assert_eq!(
            sums["blender-4.2.9-macos-arm64.dmg"],
            "955e17301e635610918b24b71c3f4f0f3fc7c60fcfa202656249360747bf48e5"
        );
        assert!(sums.contains_key("blender-4.2.9-windows-x64.zip"));
    }

    #[test]
    fn series_urls() {
        let client = ReleaseClient::with_base_url("https://mirror.example/blender");
        assert_eq!(
            client.series_url(Series::new(4, 2)),
            "https://mirror.example/blender/Blender4.2/"
        );
    }
}
