//! A small file logger behind the `log` facade.

use std::fs::{self, File, OpenOptions};
use std::io::Write as _;
use std::path::Path;
use std::sync::Mutex;

use log::{Level, LevelFilter, Log, Metadata, Record};

/// Size after which the log is moved to `kybos.log.old` at start-up.
const MAX_LOG_BYTES: u64 = 1024 * 1024;

/// Environment variable that raises the level, e.g. `KYBOS_LOG=debug`.
const LEVEL_VAR: &str = "KYBOS_LOG";

struct FileLogger {
    file: Mutex<Option<File>>,
    level: LevelFilter,
}

impl Log for FileLogger {
    fn enabled(&self, metadata: &Metadata<'_>) -> bool {
        // Dependencies (HTTP, TLS, windowing) are chatty below `Warn`, so only Kybos crates follow the configured level.
        let own = metadata.target().starts_with("kybos");
        let limit = if own {
            self.level
        } else {
            self.level.min(LevelFilter::Warn)
        };
        metadata.level() <= limit
    }

    fn log(&self, record: &Record<'_>) {
        if !self.enabled(record.metadata()) {
            return;
        }
        let line = format!(
            "{} {:<5} {}: {}\n",
            kybos_core::time::format_utc(kybos_core::time::now_unix()),
            record.level(),
            record.target(),
            record.args()
        );
        if cfg!(debug_assertions) || record.level() <= Level::Warn {
            eprint!("{line}");
        }
        if let Ok(mut guard) = self.file.lock()
            && let Some(file) = guard.as_mut()
        {
            let _ = file.write_all(line.as_bytes());
        }
    }

    fn flush(&self) {
        if let Ok(mut guard) = self.file.lock()
            && let Some(file) = guard.as_mut()
        {
            let _ = file.flush();
        }
    }
}

/// Installs the logger, appending to `path`. Logging to stderr continues if the file cannot be opened.
pub(crate) fn init(path: &Path) {
    let level = std::env::var(LEVEL_VAR)
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(LevelFilter::Info);
    let file = open_log(path);
    let logger = FileLogger {
        file: Mutex::new(file),
        level,
    };
    if log::set_boxed_logger(Box::new(logger)).is_ok() {
        log::set_max_level(level);
    }
}

fn open_log(path: &Path) -> Option<File> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).ok()?;
    }
    if fs::metadata(path).is_ok_and(|m| m.len() > MAX_LOG_BYTES) {
        let _ = fs::rename(path, path.with_extension("log.old"));
    }
    OpenOptions::new().create(true).append(true).open(path).ok()
}
