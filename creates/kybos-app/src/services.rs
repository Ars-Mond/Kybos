//! Background work: network requests, installs, profile archives, add-on scans and the process monitor.
//!
//! Every task runs on its own thread and reports through one channel of [`Event`]s. The [`Waker`] asks egui for a frame after each event, so the app handles them even while the window is hidden.

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

use kybos_addons::{Report, ScanRequest};
use kybos_backup::{
    Category, ImportOptions, ImportReport, ProfileArchive, Source, import_archive, plan_export,
    write_archive,
};
use kybos_core::library::{self, DetectedBuild};
use kybos_core::updates::{UpdateCandidate, find_patch_updates};
use kybos_core::{InstalledBuild, ProcessMonitor, Release, RunningInstance, Series, Target};
use kybos_platform::instance::InstanceMessage;
use kybos_remote::{AppRelease, CancelToken, InstallRequest, Progress, ReleaseClient, Stage};

use crate::format::error_chain;
use crate::tray::TrayCommand;

/// Identifier of a long-running job.
pub(crate) type JobId = u64;

/// Interval between process scans.
const SCAN_INTERVAL: Duration = Duration::from_secs(2);
/// Scans between [`Event::Tick`]s, which keep the update schedule running while the window is hidden.
const SCANS_PER_TICK: u32 = 30;
/// Minimum interval between progress reports of one job.
const PROGRESS_INTERVAL: Duration = Duration::from_millis(100);

/// Requests egui frames from background threads once the context exists.
#[derive(Clone, Default)]
pub(crate) struct Waker(Arc<OnceLock<egui::Context>>);

impl Waker {
    /// Connects the waker to the context of the window.
    pub(crate) fn set(&self, ctx: egui::Context) {
        let _ = self.0.set(ctx);
    }

    /// Requests a frame.
    pub(crate) fn wake(&self) {
        if let Some(ctx) = self.0.get() {
            ctx.request_repaint();
        }
    }
}

/// A message from a background thread to the app.
pub(crate) enum Event {
    /// Another `kybos` process asked for the window.
    Instance(InstanceMessage),
    /// The user picked a tray menu entry or clicked the tray icon.
    Tray(TrayCommand),
    /// Current Blender processes.
    Processes(Vec<RunningInstance>),
    /// Periodic wake-up for scheduled work.
    Tick,
    /// Release series published on the download server, newest first.
    Series(Result<Vec<Series>, String>),
    /// Releases of one series, newest first.
    Releases(Series, Result<Vec<Release>, String>),
    /// Result of an update check; `manual` is set when the user started it.
    Updates {
        result: Result<Vec<UpdateCandidate>, String>,
        manual: bool,
    },
    /// The newest published Kybos release; `manual` is set when the user started the check.
    AppRelease {
        result: Result<AppRelease, String>,
        manual: bool,
    },
    /// Progress of a job; `fraction` is `None` while the total is unknown.
    Progress {
        job: JobId,
        stage: JobStage,
        fraction: Option<f32>,
    },
    /// A job ended.
    Finished { job: JobId, outcome: Outcome },
    /// Add-ons of a build; `generation` tells which request the report answers.
    Addons { generation: u64, report: Report },
}

/// Phase of a job, shown next to its progress bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum JobStage {
    /// Fetching metadata or reading sources.
    Preparing,
    /// Transferring the archive.
    Downloading,
    /// Unpacking the archive.
    Extracting,
    /// Writing files into place.
    Writing,
}

impl From<Stage> for JobStage {
    fn from(stage: Stage) -> Self {
        match stage {
            Stage::Preparing => Self::Preparing,
            Stage::Downloading => Self::Downloading,
            Stage::Extracting => Self::Extracting,
            Stage::Finishing => Self::Writing,
        }
    }
}

/// How a job ended.
pub(crate) enum Outcome {
    /// A build was installed.
    Installed(DetectedBuild),
    /// A profile archive was written.
    Exported(PathBuf),
    /// A profile archive was applied.
    Imported(ImportReport),
    /// A build was moved to the given folder.
    Moved(PathBuf),
    /// A build's files were deleted.
    Deleted,
    /// The job failed with this message.
    Failed(String),
    /// The user cancelled the job.
    Cancelled,
}

/// What a profile export reads and writes.
pub(crate) struct ExportJob {
    /// Blender user folder to read.
    pub user_dir: PathBuf,
    /// Parts to include.
    pub categories: Vec<Category>,
    /// Description of the source stored in the manifest.
    pub source: Source,
    /// Kybos settings to store when [`Category::Launcher`] is selected.
    pub launcher: Option<serde_json::Value>,
    /// Archive to write.
    pub dest: PathBuf,
}

/// Starts background work and hands out job identifiers.
pub(crate) struct Services {
    tx: Sender<Event>,
    waker: Waker,
    client: Arc<ReleaseClient>,
    next_job: JobId,
}

impl Services {
    pub(crate) fn new(tx: Sender<Event>, waker: Waker) -> Self {
        Self {
            tx,
            waker,
            client: Arc::new(ReleaseClient::new()),
            next_job: 0,
        }
    }

    /// Runs `work` on a named thread with a reporter for its events.
    fn spawn(&self, name: &str, work: impl FnOnce(&Reporter) + Send + 'static) {
        let reporter = Reporter {
            tx: self.tx.clone(),
            waker: self.waker.clone(),
        };
        if let Err(err) = thread::Builder::new()
            .name(name.to_owned())
            .spawn(move || work(&reporter))
        {
            log::error!("cannot start thread {name}: {err}");
        }
    }

    fn next_id(&mut self) -> JobId {
        self.next_job += 1;
        self.next_job
    }

    /// Loads the list of release series.
    pub(crate) fn fetch_series(&self) {
        let client = Arc::clone(&self.client);
        self.spawn("kybos-series", move |r| {
            let result = client.series().map_err(|e| error_chain(&e));
            r.send(Event::Series(result));
        });
    }

    /// Loads the releases of `series`.
    pub(crate) fn fetch_releases(&self, series: Series) {
        let client = Arc::clone(&self.client);
        self.spawn("kybos-releases", move |r| {
            let result = client.releases(series).map_err(|e| error_chain(&e));
            r.send(Event::Releases(series, result));
        });
    }

    /// Lists the add-ons and extensions of a build.
    pub(crate) fn scan_addons(&self, generation: u64, request: ScanRequest) {
        self.spawn("kybos-addons", move |r| {
            let report = kybos_addons::scan(&request);
            r.send(Event::Addons { generation, report });
        });
    }

    /// Looks for newer patch releases of the installed series.
    pub(crate) fn check_updates(
        &self,
        builds: Vec<InstalledBuild>,
        extra_lts: Vec<Series>,
        manual: bool,
    ) {
        let client = Arc::clone(&self.client);
        self.spawn("kybos-updates", move |r| {
            let result = check_updates(&client, &builds, &extra_lts);
            r.send(Event::Updates { result, manual });
        });
    }

    /// Looks up the newest published Kybos release.
    pub(crate) fn check_app_release(&self, manual: bool) {
        let client = Arc::clone(&self.client);
        self.spawn("kybos-app-release", move |r| {
            let result = client.latest_app_release().map_err(|e| error_chain(&e));
            r.send(Event::AppRelease { result, manual });
        });
    }

    /// Downloads and installs a release.
    pub(crate) fn install(&mut self, request: InstallRequest, cancel: CancelToken) -> JobId {
        let job = self.next_id();
        let client = Arc::clone(&self.client);
        self.spawn("kybos-install", move |r| {
            let mut throttle = Throttle::new();
            let result = kybos_remote::install(&client, &request, &cancel, &mut |p: Progress| {
                if throttle.ready(p.stage.into()) {
                    r.progress(job, p.stage.into(), p.fraction());
                }
            });
            let outcome = match result {
                Ok(detected) => Outcome::Installed(detected),
                Err(kybos_remote::RemoteError::Cancelled) => Outcome::Cancelled,
                Err(err) => Outcome::Failed(error_chain(&err)),
            };
            r.send(Event::Finished { job, outcome });
        });
        job
    }

    /// Writes a profile archive.
    pub(crate) fn export(&mut self, export: ExportJob) -> JobId {
        let job = self.next_id();
        self.spawn("kybos-export", move |r| {
            r.progress(job, JobStage::Preparing, None);
            let result = plan_export(&export.user_dir, &export.categories).and_then(|plan| {
                let mut throttle = Throttle::new();
                write_archive(
                    &plan,
                    export.source,
                    export.launcher.as_ref(),
                    &export.dest,
                    &mut |done, total| {
                        if throttle.ready(JobStage::Writing) {
                            r.progress(job, JobStage::Writing, ratio(done, total));
                        }
                    },
                )
            });
            let outcome = match result {
                Ok(_) => Outcome::Exported(export.dest),
                Err(err) => Outcome::Failed(error_chain(&err)),
            };
            r.send(Event::Finished { job, outcome });
        });
        job
    }

    /// Applies a profile archive to a Blender user folder.
    pub(crate) fn import(
        &mut self,
        archive: ProfileArchive,
        user_dir: PathBuf,
        options: ImportOptions,
    ) -> JobId {
        let job = self.next_id();
        self.spawn("kybos-import", move |r| {
            let mut throttle = Throttle::new();
            let result = import_archive(&archive, &user_dir, &options, &mut |done, total| {
                if throttle.ready(JobStage::Writing) {
                    r.progress(job, JobStage::Writing, ratio(done, total));
                }
            });
            let outcome = match result {
                Ok(report) => Outcome::Imported(report),
                Err(err) => Outcome::Failed(error_chain(&err)),
            };
            r.send(Event::Finished { job, outcome });
        });
        job
    }

    /// Moves a build into `parent`.
    pub(crate) fn move_build(&mut self, build: InstalledBuild, parent: PathBuf) -> JobId {
        let job = self.next_id();
        self.spawn("kybos-move", move |r| {
            r.progress(job, JobStage::Writing, None);
            let outcome = match library::move_build_files(&build, &parent) {
                Ok(path) => Outcome::Moved(path),
                Err(err) => Outcome::Failed(error_chain(&err)),
            };
            r.send(Event::Finished { job, outcome });
        });
        job
    }

    /// Deletes a build's files.
    pub(crate) fn delete_build(&mut self, build: InstalledBuild) -> JobId {
        let job = self.next_id();
        self.spawn("kybos-delete", move |r| {
            r.progress(job, JobStage::Writing, None);
            let outcome = match library::delete_build_files(&build) {
                Ok(()) => Outcome::Deleted,
                Err(err) => Outcome::Failed(error_chain(&err)),
            };
            r.send(Event::Finished { job, outcome });
        });
        job
    }

    /// Starts scanning processes of the builds in `builds` until the app exits.
    pub(crate) fn start_monitor(&self, builds: Arc<Mutex<Vec<InstalledBuild>>>) {
        self.spawn("kybos-processes", move |r| {
            let mut monitor = match ProcessMonitor::new() {
                Ok(monitor) => monitor,
                Err(err) => {
                    log::warn!("process monitoring is unavailable: {err}");
                    return;
                }
            };
            let mut last: Vec<RunningInstance> = Vec::new();
            let mut scans: u32 = 0;
            loop {
                let snapshot = match builds.lock() {
                    Ok(guard) => guard.clone(),
                    Err(poisoned) => poisoned.into_inner().clone(),
                };
                let found = monitor.scan(&snapshot);
                if found != last {
                    last.clone_from(&found);
                    if !r.send(Event::Processes(found)) {
                        break;
                    }
                }
                scans = scans.wrapping_add(1);
                if scans.is_multiple_of(SCANS_PER_TICK) && !r.send(Event::Tick) {
                    break;
                }
                thread::sleep(SCAN_INTERVAL);
            }
        });
    }
}

/// Sends events from one background thread.
struct Reporter {
    tx: Sender<Event>,
    waker: Waker,
}

impl Reporter {
    /// Sends `event`; returns `false` once the app has exited.
    fn send(&self, event: Event) -> bool {
        let sent = self.tx.send(event).is_ok();
        self.waker.wake();
        sent
    }

    fn progress(&self, job: JobId, stage: JobStage, fraction: Option<f32>) {
        self.send(Event::Progress {
            job,
            stage,
            fraction,
        });
    }
}

/// Limits progress reports to one per [`PROGRESS_INTERVAL`], except when the stage changes.
struct Throttle {
    last: Option<(Instant, JobStage)>,
}

impl Throttle {
    fn new() -> Self {
        Self { last: None }
    }

    fn ready(&mut self, stage: JobStage) -> bool {
        let now = Instant::now();
        let ready = self
            .last
            .is_none_or(|(at, last)| last != stage || now.duration_since(at) >= PROGRESS_INTERVAL);
        if ready {
            self.last = Some((now, stage));
        }
        ready
    }
}

fn ratio(done: u64, total: u64) -> Option<f32> {
    // Precision loss is irrelevant for a progress bar.
    (total > 0).then(|| (done as f64 / total as f64).clamp(0.0, 1.0) as f32)
}

/// Fetches the releases of every installed series and compares them with the library.
///
/// A series that fails to load is skipped; the check fails only if no series could be read.
fn check_updates(
    client: &ReleaseClient,
    builds: &[InstalledBuild],
    extra_lts: &[Series],
) -> Result<Vec<UpdateCandidate>, String> {
    let target = Target::host();
    let series: BTreeSet<Series> = builds
        .iter()
        .filter(|b| b.target.os == target.os)
        .map(InstalledBuild::series)
        .collect();
    let mut releases = Vec::new();
    let mut first_error = None;
    for s in &series {
        match client.releases(*s) {
            Ok(found) => releases.extend(found),
            Err(err) => {
                log::warn!("cannot load releases of {s}: {}", error_chain(&err));
                first_error.get_or_insert_with(|| error_chain(&err));
            }
        }
    }
    match first_error {
        Some(err) if releases.is_empty() => Err(err),
        _ => Ok(find_patch_updates(builds, &releases, target, extra_lts)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn throttle_passes_stage_changes() {
        let mut throttle = Throttle::new();
        assert!(throttle.ready(JobStage::Downloading));
        assert!(!throttle.ready(JobStage::Downloading));
        assert!(throttle.ready(JobStage::Extracting));
    }

    #[test]
    fn ratio_handles_unknown_totals() {
        assert_eq!(ratio(5, 0), None);
        assert_eq!(ratio(5, 10), Some(0.5));
        assert_eq!(ratio(20, 10), Some(1.0));
    }
}
