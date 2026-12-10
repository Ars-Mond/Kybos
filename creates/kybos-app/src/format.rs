//! Formatting helpers for sizes and errors.

use std::error::Error;

/// Formats a byte count with a binary unit, e.g. `312 MB` or `1.4 GB`.
pub(crate) fn bytes(value: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut unit = 0;
    let mut scaled = value;
    let mut remainder = 0;
    while scaled >= 1024 && unit + 1 < UNITS.len() {
        remainder = scaled % 1024;
        scaled /= 1024;
        unit += 1;
    }
    let name = UNITS.get(unit).copied().unwrap_or("B");
    if unit >= 3 && scaled < 10 {
        // One decimal for small gigabyte values; tenths are computed in integers to avoid float casts.
        let tenths = remainder * 10 / 1024;
        format!("{scaled}.{tenths} {name}")
    } else {
        format!("{scaled} {name}")
    }
}

/// Joins an error with its sources: `cannot download: connection reset`.
pub(crate) fn error_chain(err: &dyn Error) -> String {
    let mut text = err.to_string();
    let mut source = err.source();
    while let Some(cause) = source {
        let cause_text = cause.to_string();
        // Wrapping errors often repeat their source's message; skip exact repeats.
        if !text.ends_with(&cause_text) {
            text.push_str(": ");
            text.push_str(&cause_text);
        }
        source = cause.source();
    }
    text
}

/// Replaces `{name}` placeholders in a translated template.
pub(crate) fn fill(template: &str, values: &[(&str, &str)]) -> String {
    let mut text = template.to_owned();
    for (name, value) in values {
        text = text.replace(&format!("{{{name}}}"), value);
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bytes_use_binary_units() {
        assert_eq!(bytes(0), "0 B");
        assert_eq!(bytes(1023), "1023 B");
        assert_eq!(bytes(2048), "2 KB");
        assert_eq!(bytes(300 * 1024 * 1024), "300 MB");
        assert_eq!(bytes(1536 * 1024 * 1024), "1.5 GB");
        assert_eq!(bytes(20 * 1024 * 1024 * 1024), "20 GB");
    }

    #[test]
    fn error_chain_joins_sources() {
        let inner = std::io::Error::other("disk full");
        let outer = kybos_core::CoreError::Io {
            action: "write",
            path: "a".into(),
            source: inner,
        };
        let text = error_chain(&outer);
        assert!(text.ends_with("disk full"), "{text}");
    }

    #[test]
    fn fill_replaces_placeholders() {
        assert_eq!(
            fill("{a} of {b}", &[("a", "1"), ("b", "2")]),
            "1 of 2".to_owned()
        );
    }
}
