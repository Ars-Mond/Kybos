//! Running Blender instances.

use std::path::Path;

use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

use crate::error::CoreError;
use crate::library::{BuildId, InstalledBuild, normalize_path};

/// A Blender process that belongs to an installed build.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunningInstance {
    /// Process ID.
    pub pid: u32,
    /// Build the executable belongs to.
    pub build: BuildId,
    /// Start time as a Unix timestamp.
    pub started_at: u64,
    /// Resident memory in bytes.
    pub memory: u64,
}

/// Finds running Blender processes and attributes them to builds by executable path.
///
/// Processes started outside Kybos are counted too. Helper executables such as `blender-launcher.exe` are ignored because they exit right after starting Blender.
pub struct ProcessMonitor {
    system: System,
}

impl ProcessMonitor {
    /// Creates a monitor.
    ///
    /// # Errors
    ///
    /// Returns [`CoreError::ProcessInfo`] if the platform does not expose process information.
    pub fn new() -> Result<Self, CoreError> {
        let system = System::new().map_err(|e| CoreError::ProcessInfo(e.to_string()))?;
        Ok(Self { system })
    }

    /// Refreshes the process list and returns the instances of `builds`.
    pub fn scan(&mut self, builds: &[InstalledBuild]) -> Vec<RunningInstance> {
        self.system.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::nothing()
                .with_exe(UpdateKind::OnlyIfNotSet)
                .with_memory(),
        );
        let roots: Vec<(String, &BuildId)> = builds
            .iter()
            .map(|b| (normalize_path(&b.path) + "/", &b.id))
            .collect();
        let mut instances: Vec<RunningInstance> = self
            .system
            .processes()
            .values()
            .filter_map(|process| {
                let exe = process.exe()?;
                if !is_blender_binary(exe) {
                    return None;
                }
                let exe = normalize_path(exe);
                let (_, id) = roots
                    .iter()
                    .find(|(root, _)| exe.starts_with(root.as_str()))?;
                Some(RunningInstance {
                    pid: process.pid().as_u32(),
                    build: (*id).clone(),
                    started_at: process.start_time(),
                    memory: process.memory(),
                })
            })
            .collect();
        instances.sort_by_key(|i| (i.build.clone(), i.started_at, i.pid));
        instances
    }

    /// Asks the operating system to terminate a process and returns whether the signal was sent.
    pub fn terminate(&self, pid: u32) -> bool {
        self.system
            .process(Pid::from_u32(pid))
            .is_some_and(sysinfo::Process::kill)
    }
}

/// Returns `true` for the main Blender executable on any platform.
fn is_blender_binary(exe: &Path) -> bool {
    exe.file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|name| matches!(name, "blender.exe" | "blender" | "Blender"))
}

/// Counts instances per build.
#[must_use]
pub fn count_by_build(instances: &[RunningInstance]) -> Vec<(BuildId, usize)> {
    let mut counts: Vec<(BuildId, usize)> = Vec::new();
    for instance in instances {
        match counts.iter_mut().find(|(id, _)| *id == instance.build) {
            Some((_, n)) => *n += 1,
            None => counts.push((instance.build.clone(), 1)),
        }
    }
    counts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognises_blender_binaries() {
        assert!(is_blender_binary(Path::new("/opt/b/blender")));
        assert!(is_blender_binary(Path::new(r"C:\b\blender.exe")));
        assert!(is_blender_binary(Path::new(
            "/A/Blender.app/Contents/MacOS/Blender"
        )));
        assert!(!is_blender_binary(Path::new(r"C:\b\blender-launcher.exe")));
        assert!(!is_blender_binary(Path::new("/opt/b/python3.11")));
    }

    #[test]
    fn counts_per_build() {
        let instance = |id: &str, pid| RunningInstance {
            pid,
            build: BuildId(id.into()),
            started_at: 0,
            memory: 0,
        };
        let counts = count_by_build(&[instance("a", 1), instance("b", 2), instance("a", 3)]);
        assert_eq!(counts, [(BuildId("a".into()), 2), (BuildId("b".into()), 1)]);
    }

    #[test]
    fn monitor_scans_without_builds() {
        if let Ok(mut monitor) = ProcessMonitor::new() {
            assert!(monitor.scan(&[]).is_empty());
        }
    }
}
