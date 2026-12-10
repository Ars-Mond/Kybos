//! A single running Kybos per user.
//!
//! The first instance holds an exclusive lock on `instance.lock` and listens on a loopback TCP port written to `instance.port` together with a random token. A second instance fails to take the lock, sends `"<token> show"` to that port and exits, and the first instance brings its window forward. The token keeps other local programs from driving the launcher.

use std::collections::hash_map::RandomState;
use std::fs::{self, File, OpenOptions, TryLockError};
use std::hash::BuildHasher;
use std::io::{BufRead, BufReader, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use crate::error::PlatformError;

const LOCK_FILE: &str = "instance.lock";
const PORT_FILE: &str = "instance.port";

/// Request sent from a second instance to the first one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstanceMessage {
    /// Show and focus the main window.
    Show,
}

/// Outcome of [`acquire`].
pub enum Instance {
    /// This process is the only instance.
    Primary(PrimaryInstance),
    /// Another instance is running.
    Secondary,
}

/// The lock and listener of the first instance. Dropping it releases the lock.
pub struct PrimaryInstance {
    _lock: File,
    listener: TcpListener,
    token: String,
}

impl PrimaryInstance {
    /// Handles messages from later instances on a background thread, calling `on_message` for each valid one.
    ///
    /// # Errors
    ///
    /// Returns [`PlatformError::Instance`] if the thread cannot be started.
    pub fn listen(
        self,
        on_message: impl Fn(InstanceMessage) + Send + 'static,
    ) -> Result<JoinHandle<()>, PlatformError> {
        thread::Builder::new()
            .name("kybos-instance".to_owned())
            .spawn(move || {
                let Self {
                    _lock,
                    listener,
                    token,
                } = self;
                for stream in listener.incoming().flatten() {
                    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
                    let mut line = String::new();
                    if BufReader::new(stream).read_line(&mut line).is_err() {
                        continue;
                    }
                    match parse_message(&line, &token) {
                        Some(message) => on_message(message),
                        None => log::warn!("ignored an invalid instance message"),
                    }
                }
            })
            .map_err(PlatformError::Instance)
    }
}

/// Decodes `"<token> <command>"`.
fn parse_message(line: &str, token: &str) -> Option<InstanceMessage> {
    let (received, command) = line.trim().split_once(' ')?;
    if received != token {
        return None;
    }
    match command {
        "show" => Some(InstanceMessage::Show),
        _ => None,
    }
}

/// Takes the instance lock in `dir`.
///
/// # Errors
///
/// Returns [`PlatformError::Io`] if the lock or port file cannot be created and [`PlatformError::Instance`] if the loopback listener cannot be opened.
pub fn acquire(dir: &Path) -> Result<Instance, PlatformError> {
    fs::create_dir_all(dir).map_err(|e| PlatformError::io("create directory", dir, e))?;
    let lock_path = dir.join(LOCK_FILE);
    let lock = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&lock_path)
        .map_err(|e| PlatformError::io("open", &lock_path, e))?;
    match lock.try_lock() {
        Ok(()) => {}
        Err(TryLockError::WouldBlock) => return Ok(Instance::Secondary),
        Err(TryLockError::Error(e)) => return Err(PlatformError::io("lock", &lock_path, e)),
    }
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).map_err(PlatformError::Instance)?;
    let port = listener
        .local_addr()
        .map_err(PlatformError::Instance)?
        .port();
    let token = random_token();
    let port_path = port_file(dir);
    fs::write(&port_path, format!("{port} {token}"))
        .map_err(|e| PlatformError::io("write", &port_path, e))?;
    Ok(Instance::Primary(PrimaryInstance {
        _lock: lock,
        listener,
        token,
    }))
}

/// Sends `message` to the first instance.
///
/// # Errors
///
/// Returns [`PlatformError::Io`] if the port file is unreadable and [`PlatformError::Instance`] if the instance does not answer.
pub fn notify_primary(dir: &Path, message: InstanceMessage) -> Result<(), PlatformError> {
    let port_path = port_file(dir);
    let text =
        fs::read_to_string(&port_path).map_err(|e| PlatformError::io("read", &port_path, e))?;
    let (port, token) = text.trim().split_once(' ').ok_or_else(|| {
        PlatformError::Instance(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "malformed port file",
        ))
    })?;
    let port: u16 = port.parse().map_err(|_| {
        PlatformError::Instance(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "malformed port number",
        ))
    })?;
    let address = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    let mut stream = TcpStream::connect_timeout(&address, Duration::from_secs(2))
        .map_err(PlatformError::Instance)?;
    let command = match message {
        InstanceMessage::Show => "show",
    };
    stream
        .write_all(format!("{token} {command}\n").as_bytes())
        .map_err(PlatformError::Instance)
}

fn port_file(dir: &Path) -> PathBuf {
    dir.join(PORT_FILE)
}

/// A per-run random token; `RandomState` is seeded from the operating system's random source.
fn random_token() -> String {
    let state = RandomState::new();
    let a = state.hash_one(std::process::id());
    let b = state.hash_one(std::time::SystemTime::now());
    format!("{a:016x}{b:016x}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    #[test]
    fn parses_messages() {
        assert_eq!(
            parse_message("abc show\n", "abc"),
            Some(InstanceMessage::Show)
        );
        assert_eq!(parse_message("xyz show", "abc"), None);
        assert_eq!(parse_message("abc quit", "abc"), None);
        assert_eq!(parse_message("", "abc"), None);
    }

    #[test]
    fn second_instance_reaches_the_first() {
        let dir = std::env::temp_dir().join(format!("kybos-instance-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let Instance::Primary(primary) = acquire(&dir).unwrap() else {
            panic!("first acquire must be primary");
        };
        assert!(matches!(acquire(&dir).unwrap(), Instance::Secondary));

        let (tx, rx) = mpsc::channel();
        primary
            .listen(move |m| {
                let _ = tx.send(m);
            })
            .unwrap();
        notify_primary(&dir, InstanceMessage::Show).unwrap();
        assert_eq!(
            rx.recv_timeout(Duration::from_secs(5)).unwrap(),
            InstanceMessage::Show
        );
    }
}
