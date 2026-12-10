//! Checks against the real download.blender.org index.
//!
//! These tests need network access, so they are ignored by default: `cargo test -p kybos-remote -- --ignored`.

use kybos_core::{Arch, Os, Series, Target};
use kybos_remote::ReleaseClient;

#[test]
#[ignore = "needs network access"]
fn lists_series_and_releases() {
    let client = ReleaseClient::new();
    let series = client.series().expect("root listing");
    assert!(series.contains(&Series::new(4, 2)));
    assert!(series.windows(2).all(|w| w[0] > w[1]), "newest first");

    let releases = client.releases(Series::new(4, 2)).expect("4.2 listing");
    let newest = releases.first().expect("at least one release");
    assert!(newest.version.patch >= 9);
    let windows = Target {
        os: Os::Windows,
        arch: Arch::X64,
    };
    let artifact = newest.artifact_for(windows).expect("windows archive");
    assert!(artifact.size.is_some_and(|s| s > 100_000_000));

    let checksums = client
        .checksums(newest.checksum_url.as_deref().expect("checksum list"))
        .expect("checksum list");
    assert_eq!(
        checksums.get(&artifact.file_name).map(String::len),
        Some(64)
    );
}
