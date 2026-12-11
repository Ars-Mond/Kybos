//! The launcher window: state, background events, actions and the shell around the pages.

mod addons;
mod catalog;
mod editor;
mod library;
mod profiles;
mod running;
mod settings;

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use egui::{Align, CornerRadius, Frame, Layout, Margin, Sense, Stroke, Ui, ViewportCommand, vec2};
use kybos_core::process::count_by_build;
use kybos_core::store::{load_json_or_default, save_json};
use kybos_core::time::now_unix;
use kybos_core::updates::UpdateCandidate;
use kybos_core::{
    AppDirs, Artifact, BuildId, InstalledBuild, Library, RunningInstance, Settings, Target,
    ThemePreference, Version,
};
use kybos_platform::association::{self, AssociationStatus, BlendHandler};
use kybos_platform::autostart;
use kybos_platform::instance::InstanceMessage;
use kybos_remote::{AppRelease, CancelToken, InstallRequest};
use kybos_ui::tokens::{border, size, space};
use kybos_ui::widgets::{self, Button, ControlSize, IconButton, Variant};
use kybos_ui::{Icon, Palette, Tone, Type};

use crate::format::fill;
use crate::i18n::{self, Strings};
use crate::services::{Event, JobId, JobStage, Outcome, Services, Waker};
use crate::state::{AppUpdate, State};
use crate::tray::{Tray, TrayBuild, TrayCommand, TrayModel};

use self::addons::AddonsView;
use self::catalog::CatalogView;
use self::editor::{EditorOutcome, LaunchEditor};
use self::library::LibraryView;
use self::profiles::ProfilesView;
use self::running::RunningView;
use self::settings::SettingsView;

/// Delay before a failed scheduled update check is retried.
const RETRY_SECS: u64 = 30 * 60;

/// Version of the running Kybos.
fn app_version() -> Version {
    env!("CARGO_PKG_VERSION")
        .parse()
        .expect("the package version is a major.minor.patch number")
}

/// A Kybos version as its release tags spell it, always with the patch number.
///
/// The [`Version`] display follows Blender and drops a zero patch below 2.83, which would turn Kybos 0.3.0 into 0.3.
fn app_version_text(version: Version) -> String {
    format!("{}.{}.{}", version.major, version.minor, version.patch)
}

/// Margins around the page column in the central panel.
const PAGE_MARGIN: Margin = Margin::symmetric(32, 28);

/// Widest the page column gets in a wide window.
const PAGE_MAX_WIDTH: f32 = 1040.0;

/// A page of the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Page {
    Library,
    Catalog,
    Running,
    Addons,
    Profiles,
    Settings,
}

/// A long-running task shown with a progress bar.
struct Job {
    id: JobId,
    kind: JobKind,
    title: String,
    stage: JobStage,
    fraction: Option<f32>,
    cancel: Option<CancelToken>,
}

/// What a job does, with the data needed when it ends.
enum JobKind {
    /// Installing `version` for `target`. `replaces` names the older build of the series whose settings the new one takes over.
    Install {
        version: Version,
        target: Target,
        replaces: Option<BuildId>,
        auto: bool,
    },
    Export,
    /// Importing a profile; `apply_launcher` applies its Kybos settings afterwards.
    Import {
        apply_launcher: bool,
    },
    Move(BuildId),
    Delete(BuildId),
}

/// A user request collected while drawing and applied after the frame's widgets.
enum Action {
    Navigate(Page),
    Launch(BuildId),
    ToggleFavorite(BuildId),
    SetPreferred(BuildId),
    OpenPath(PathBuf),
    /// Edit launch options of a build, or the defaults for `None`.
    EditLaunch(Option<BuildId>),
    Rename(BuildId, String),
    Remove {
        id: BuildId,
        delete_files: bool,
    },
    MoveBuild(BuildId),
    AddFolder,
    ScanLibrary,
    CheckUpdates,
    CheckAppRelease,
    OpenAppRelease,
    InstallUpdate(UpdateCandidate),
    Install {
        version: Version,
        artifact: Artifact,
        checksum_url: Option<String>,
        choose_folder: bool,
    },
    CancelJob(JobId),
    Terminate(u32),
    RegisterAssociation,
    UnregisterAssociation,
    ChangeLibraryDir,
}

/// The launcher application.
pub(crate) struct KybosApp {
    ctx: egui::Context,
    dirs: AppDirs,
    exe: PathBuf,
    settings: Settings,
    saved_settings: Settings,
    library: Library,
    library_dirty: bool,
    state: State,
    state_dirty: bool,
    t: &'static Strings,
    page: Page,
    events: Receiver<Event>,
    services: Services,
    shared_builds: Arc<Mutex<Vec<InstalledBuild>>>,
    tray: Option<Tray>,
    tray_model: Option<TrayModel>,
    toasts: widgets::Toasts,
    running: Vec<RunningInstance>,
    jobs: Vec<Job>,
    actions: Vec<Action>,
    checking_updates: bool,
    retry_at: u64,
    checking_app_release: bool,
    app_retry_at: u64,
    association: AssociationStatus,
    quitting: bool,
    catalog: CatalogView,
    library_view: LibraryView,
    running_view: RunningView,
    addons_view: AddonsView,
    profiles: ProfilesView,
    settings_view: SettingsView,
    editor: Option<LaunchEditor>,
}

impl KybosApp {
    /// Loads the saved state, starts the background services and creates the tray icon.
    pub(crate) fn new(
        ctx: &egui::Context,
        dirs: AppDirs,
        tx: Sender<Event>,
        events: Receiver<Event>,
        waker: Waker,
    ) -> Self {
        let mut settings: Settings = load_json_or_default(&dirs.settings_file());
        let mut library: Library = load_json_or_default(&dirs.library_file());
        let mut state: State = load_json_or_default(&dirs.state_file());
        let known_update = state.app_update.clone();
        state.forget_installed_app(app_version());
        let added = library.import_from(&[settings.library_dir(&dirs)]);
        if !added.is_empty() {
            log::info!("found {} new builds in the library folder", added.len());
        }
        let exe = std::env::current_exe().unwrap_or_else(|err| {
            log::warn!("cannot locate the Kybos executable: {err}");
            PathBuf::from("kybos")
        });
        // The system entry is the source of truth; refreshing it keeps the path valid after Kybos moved.
        settings.autostart = autostart::is_enabled();
        if settings.autostart
            && let Err(err) = autostart::set_enabled(true, &exe)
        {
            log::warn!("cannot refresh the autostart entry: {err}");
        }
        apply_theme(ctx, settings.theme);
        crate::tray::install_handlers(tx.clone(), waker.clone());
        let services = Services::new(tx, waker);
        let shared_builds = Arc::new(Mutex::new(library.builds.clone()));
        services.start_monitor(Arc::clone(&shared_builds));
        let association = association::status(&exe);
        let t = i18n::strings(settings.language);
        let mut app = Self {
            ctx: ctx.clone(),
            dirs,
            exe,
            saved_settings: settings.clone(),
            settings_view: SettingsView::new(&settings),
            settings,
            library,
            library_dirty: !added.is_empty(),
            state_dirty: state.app_update != known_update,
            state,
            t,
            page: Page::Library,
            events,
            services,
            shared_builds,
            tray: None,
            tray_model: None,
            toasts: widgets::Toasts::default(),
            running: Vec::new(),
            jobs: Vec::new(),
            actions: Vec::new(),
            checking_updates: false,
            retry_at: 0,
            checking_app_release: false,
            app_retry_at: 0,
            association,
            quitting: false,
            catalog: CatalogView::default(),
            library_view: LibraryView::default(),
            running_view: RunningView::default(),
            addons_view: AddonsView::default(),
            profiles: ProfilesView::default(),
            editor: None,
        };
        let model = app.build_tray_model();
        match Tray::new(&model) {
            Ok(tray) => {
                app.tray = Some(tray);
                app.tray_model = Some(model);
            }
            Err(err) => {
                log::warn!("the tray icon is unavailable, closing the window quits: {err:#}")
            }
        }
        app
    }

    fn toast(&mut self, tone: Tone, text: impl Into<String>) {
        self.toasts.push(&self.ctx, tone, text);
    }

    fn library_dir(&self) -> PathBuf {
        self.settings.library_dir(&self.dirs)
    }

    fn running_count(&self, id: &BuildId) -> usize {
        self.running.iter().filter(|r| &r.build == id).count()
    }

    // -----------------------------------------------------------------------
    // Events
    // -----------------------------------------------------------------------

    fn handle_event(&mut self, event: Event) {
        match event {
            Event::Instance(InstanceMessage::Show) | Event::Tray(TrayCommand::Show) => {
                self.show_window();
            }
            Event::Tray(TrayCommand::Launch(id)) => self.launch(&id),
            Event::Tray(TrayCommand::CheckUpdates) => self.start_update_check(true),
            Event::Tray(TrayCommand::CheckAppRelease) => self.start_app_release_check(true),
            Event::Tray(TrayCommand::OpenAppRelease) => self.open_app_release(),
            Event::Tray(TrayCommand::Quit) => self.quit(),
            Event::Processes(list) => self.running = list,
            Event::Tick => {}
            Event::Series(result) => self.catalog.on_series(result),
            Event::Releases(series, result) => self.catalog.on_releases(series, result),
            Event::Updates { result, manual } => self.on_updates(result, manual),
            Event::AppRelease { result, manual } => self.on_app_release(result, manual),
            Event::Progress {
                job,
                stage,
                fraction,
            } => {
                if let Some(job) = self.jobs.iter_mut().find(|j| j.id == job) {
                    job.stage = stage;
                    job.fraction = fraction;
                }
            }
            Event::Finished { job, outcome } => self.on_finished(job, outcome),
            Event::Addons { generation, report } => {
                self.addons_view.on_report(generation, report);
            }
        }
    }

    fn show_window(&self) {
        self.ctx.send_viewport_cmd(ViewportCommand::Visible(true));
        self.ctx
            .send_viewport_cmd(ViewportCommand::Minimized(false));
        self.ctx.send_viewport_cmd(ViewportCommand::Focus);
    }

    fn quit(&mut self) {
        self.quitting = true;
        self.ctx.send_viewport_cmd(ViewportCommand::Close);
    }

    /// Opens `page`; the add-ons page rescans on every visit, since Blender may have changed its add-ons meanwhile.
    fn navigate(&mut self, page: Page) {
        if page == Page::Addons && self.page != page {
            self.addons_view.invalidate();
        }
        self.page = page;
    }

    /// Hides the window instead of closing it while the tray icon exists.
    fn handle_close(&mut self, ctx: &egui::Context) {
        if self.quitting || !ctx.input(|i| i.viewport().close_requested()) {
            return;
        }
        if self.settings.close_to_tray && self.tray.is_some() {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            ctx.send_viewport_cmd(ViewportCommand::Visible(false));
        } else {
            self.quitting = true;
        }
    }

    fn launch(&mut self, id: &BuildId) {
        let Some(build) = self.library.get(id) else {
            self.toast(Tone::Danger, self.t.toast_build_missing);
            return;
        };
        let options = build
            .launch
            .as_ref()
            .unwrap_or(&self.settings.default_launch);
        let name = build.display_name();
        match kybos_core::launch::launch(build, options, &[]) {
            Ok(pid) => {
                log::info!("started {name} (pid {pid})");
                self.toast(
                    Tone::Success,
                    fill(self.t.toast_launched, &[("name", &name)]),
                );
            }
            Err(err) => {
                log::warn!("cannot start {name}: {err}");
                let text = fill(
                    self.t.toast_launch_failed,
                    &[("name", &name), ("error", &err.to_string())],
                );
                self.toast(Tone::Danger, text);
            }
        }
    }

    // -----------------------------------------------------------------------
    // Updates
    // -----------------------------------------------------------------------

    fn start_update_check(&mut self, manual: bool) {
        if self.checking_updates {
            return;
        }
        let host_builds: Vec<InstalledBuild> = self
            .library
            .builds
            .iter()
            .filter(|b| b.target.os == Target::host().os)
            .cloned()
            .collect();
        if host_builds.is_empty() {
            self.state.last_check = Some(now_unix());
            self.state_dirty = true;
            if manual {
                self.toast(Tone::Info, self.t.toast_nothing_to_check);
            }
            return;
        }
        self.checking_updates = true;
        self.services
            .check_updates(host_builds, self.settings.extra_lts.clone(), manual);
    }

    fn schedule_updates(&mut self) {
        if !self.settings.updates.enabled {
            return;
        }
        let now = now_unix();
        let interval = self.settings.updates.interval_secs();
        if !self.checking_updates && now >= self.retry_at && self.state.check_due(now, interval) {
            self.start_update_check(false);
        }
        if !self.checking_app_release
            && now >= self.app_retry_at
            && self.state.app_check_due(now, interval)
        {
            self.start_app_release_check(false);
        }
    }

    fn start_app_release_check(&mut self, manual: bool) {
        if self.checking_app_release {
            return;
        }
        self.checking_app_release = true;
        self.services.check_app_release(manual);
    }

    /// Records the newest published Kybos release. A newer release is announced when it is new to Kybos or the user asked; a manual check also reports that Kybos is up to date or that the check failed.
    fn on_app_release(&mut self, result: Result<AppRelease, String>, manual: bool) {
        self.checking_app_release = false;
        let now = now_unix();
        let t = self.t;
        match result {
            Ok(release) => {
                self.state.last_app_check = Some(now);
                self.state.last_app_error = None;
                self.state_dirty = true;
                let running = app_version();
                if release.version > running {
                    log::info!(
                        "Kybos {} is available at {}",
                        app_version_text(release.version),
                        release.url
                    );
                    let announce = manual
                        || self
                            .state
                            .app_update
                            .as_ref()
                            .is_none_or(|known| known.version != release.version);
                    if announce {
                        let version = app_version_text(release.version);
                        self.toast(
                            Tone::Info,
                            fill(t.toast_app_update, &[("version", &version)]),
                        );
                    }
                    self.state.app_update = Some(AppUpdate {
                        version: release.version,
                        url: release.url,
                    });
                } else {
                    self.state.app_update = None;
                    if manual {
                        let version = app_version_text(running);
                        self.toast(
                            Tone::Success,
                            fill(t.toast_app_up_to_date, &[("version", &version)]),
                        );
                    }
                }
            }
            Err(err) => {
                log::warn!("Kybos release check failed: {err}");
                self.app_retry_at = now + RETRY_SECS;
                self.state.last_app_error = Some(err.clone());
                self.state_dirty = true;
                if manual {
                    self.toast(
                        Tone::Danger,
                        fill(t.toast_app_check_failed, &[("error", &err)]),
                    );
                }
            }
        }
    }

    /// Opens the page of the newer Kybos release in the browser, if one was found.
    fn open_app_release(&mut self) {
        let Some(update) = &self.state.app_update else {
            return;
        };
        if let Err(err) = kybos_platform::shell::open_url(&update.url) {
            self.toast(Tone::Danger, err.to_string());
        }
    }

    fn on_updates(&mut self, result: Result<Vec<UpdateCandidate>, String>, manual: bool) {
        self.checking_updates = false;
        let now = now_unix();
        match result {
            Ok(found) => {
                self.state.last_check = Some(now);
                self.state.last_error = None;
                self.state.updates = found;
                self.state.prune_installed(&self.library, Target::host());
                self.state_dirty = true;
                log::info!(
                    "update check found {} patch releases",
                    self.state.updates.len()
                );
                if self.settings.updates.auto_install_lts {
                    let lts: Vec<UpdateCandidate> = self
                        .state
                        .updates
                        .iter()
                        .filter(|c| c.lts)
                        .cloned()
                        .collect();
                    for candidate in lts {
                        self.install_update(&candidate, true);
                    }
                }
                if manual {
                    let pending = self
                        .state
                        .updates
                        .iter()
                        .filter(|c| !self.is_installing(c.available, c.artifact.target))
                        .count();
                    if pending == 0 && self.state.updates.is_empty() {
                        self.toast(Tone::Success, self.t.toast_up_to_date);
                    } else if pending > 0 {
                        let text = fill(
                            self.t.toast_updates_found,
                            &[("count", &pending.to_string())],
                        );
                        self.toast(Tone::Info, text);
                    }
                }
            }
            Err(err) => {
                log::warn!("update check failed: {err}");
                self.retry_at = now + RETRY_SECS;
                self.state.last_error = Some(err.clone());
                self.state_dirty = true;
                if manual {
                    let text = fill(self.t.toast_check_failed, &[("error", &err)]);
                    self.toast(Tone::Danger, text);
                }
            }
        }
    }

    fn is_installing(&self, version: Version, target: Target) -> bool {
        self.jobs.iter().any(|j| {
            matches!(j.kind, JobKind::Install { version: v, target: t, .. } if v == version && t.os == target.os)
        })
    }

    fn install_update(&mut self, candidate: &UpdateCandidate, auto: bool) {
        let replaces = self
            .library
            .builds
            .iter()
            .filter(|b| {
                b.series() == candidate.series
                    && b.version == candidate.installed
                    && b.target.os == candidate.artifact.target.os
            })
            .map(|b| b.id.clone())
            .next();
        let parent = self.library_dir();
        self.start_install(
            candidate.available,
            candidate.artifact.clone(),
            candidate.checksum_url.clone(),
            parent,
            replaces,
            auto,
        );
    }

    fn start_install(
        &mut self,
        version: Version,
        artifact: Artifact,
        checksum_url: Option<String>,
        parent_dir: PathBuf,
        replaces: Option<BuildId>,
        auto: bool,
    ) {
        if self.is_installing(version, artifact.target) {
            return;
        }
        let present = self
            .library
            .builds
            .iter()
            .any(|b| b.version == version && b.target == artifact.target && b.is_present());
        if present {
            if !auto {
                let text = fill(
                    self.t.toast_already_installed,
                    &[("version", &version.to_string())],
                );
                self.toast(Tone::Info, text);
            }
            return;
        }
        let target = artifact.target;
        let cancel = CancelToken::new();
        let request = InstallRequest {
            version,
            artifact,
            checksum_url,
            parent_dir,
        };
        let id = self.services.install(request, cancel.clone());
        log::info!("installing Blender {version} for {target}");
        self.jobs.push(Job {
            id,
            kind: JobKind::Install {
                version,
                target,
                replaces,
                auto,
            },
            title: fill(self.t.job_install, &[("version", &version.to_string())]),
            stage: JobStage::Preparing,
            fraction: None,
            cancel: Some(cancel),
        });
    }

    // -----------------------------------------------------------------------
    // Jobs
    // -----------------------------------------------------------------------

    fn on_finished(&mut self, job: JobId, outcome: Outcome) {
        let Some(index) = self.jobs.iter().position(|j| j.id == job) else {
            return;
        };
        let job = self.jobs.remove(index);
        match (job.kind, outcome) {
            (_, Outcome::Failed(err)) => {
                log::warn!("{} failed: {err}", job.title);
                let text = fill(
                    self.t.toast_job_failed,
                    &[("job", &job.title), ("error", &err)],
                );
                self.toast(Tone::Danger, text);
            }
            (_, Outcome::Cancelled) => {
                let text = fill(self.t.toast_job_cancelled, &[("job", &job.title)]);
                self.toast(Tone::Info, text);
            }
            (JobKind::Install { replaces, auto, .. }, Outcome::Installed(detected)) => {
                self.on_installed(detected, replaces, auto);
            }
            (JobKind::Export, Outcome::Exported(path)) => {
                let text = fill(
                    self.t.toast_exported,
                    &[("path", &path.display().to_string())],
                );
                self.toast(Tone::Success, text);
            }
            (JobKind::Import { apply_launcher }, Outcome::Imported(report)) => {
                if apply_launcher && let Some(launcher) = &report.launcher {
                    self.apply_launcher_profile(launcher);
                }
                let text = fill(
                    self.t.toast_imported,
                    &[
                        ("written", &report.written.to_string()),
                        ("skipped", &report.skipped.to_string()),
                    ],
                );
                self.toast(Tone::Success, text);
            }
            (JobKind::Move(id), Outcome::Moved(path)) => {
                if let Some(build) = self.library.get_mut(&id) {
                    build.path = path;
                    self.library_dirty = true;
                }
                self.toast(Tone::Success, self.t.toast_moved);
            }
            (JobKind::Delete(id), Outcome::Deleted) => {
                self.forget_build(&id);
                self.toast(Tone::Success, self.t.toast_deleted);
            }
            _ => log::warn!("unexpected outcome of {}", job.title),
        }
    }

    fn on_installed(
        &mut self,
        detected: kybos_core::library::DetectedBuild,
        replaces: Option<BuildId>,
        auto: bool,
    ) {
        let version = detected.version;
        let id = self.library.add_detected(detected);
        if let Some(old_id) = replaces
            && let Some(old) = self.library.get(&old_id).cloned()
        {
            if let Some(new) = self.library.get_mut(&id) {
                new.favorite = old.favorite;
                new.launch.clone_from(&old.launch);
            }
            if self.settings.preferred_build.as_ref() == Some(&old_id) {
                self.settings.preferred_build = Some(id.clone());
                self.refresh_association();
            }
            if auto && self.settings.updates.remove_replaced_lts {
                if self.running_count(&old_id) > 0 {
                    log::info!("keeping {} because it is running", old.display_name());
                } else {
                    self.delete_build(&old_id);
                }
            }
        }
        self.library_dirty = true;
        self.state.prune_installed(&self.library, Target::host());
        self.state_dirty = true;
        let text = fill(self.t.toast_installed, &[("version", &version.to_string())]);
        self.toast(Tone::Success, text);
    }

    fn delete_build(&mut self, id: &BuildId) {
        let Some(build) = self.library.get(id).cloned() else {
            return;
        };
        if self.running_count(id) > 0 {
            self.toast(Tone::Warning, self.t.toast_build_running);
            return;
        }
        let job = self.services.delete_build(build.clone());
        self.jobs.push(Job {
            id: job,
            kind: JobKind::Delete(id.clone()),
            title: fill(self.t.job_delete, &[("name", &build.display_name())]),
            stage: JobStage::Writing,
            fraction: None,
            cancel: None,
        });
    }

    /// Removes a build from the library without touching its files.
    fn forget_build(&mut self, id: &BuildId) {
        self.library.remove(id);
        if self.settings.preferred_build.as_ref() == Some(id) {
            self.settings.preferred_build = None;
        }
        self.library_dirty = true;
    }

    fn refresh_association(&mut self) {
        if matches!(
            self.association,
            AssociationStatus::NotRegistered | AssociationStatus::Unknown
        ) {
            return;
        }
        if let Err(err) = self.register_association() {
            log::warn!("cannot refresh the .blend association: {err:#}");
        }
    }

    fn register_association(&mut self) -> anyhow::Result<()> {
        let preferred = self
            .settings
            .preferred_build
            .as_ref()
            .and_then(|id| self.library.get(id))
            .or_else(|| self.library.sorted().into_iter().find(|b| b.is_present()))
            .ok_or_else(|| anyhow::anyhow!(self.t.error_no_builds))?;
        let blender = preferred.executable();
        association::register(&BlendHandler {
            launcher: &self.exe,
            blender: &blender,
        })?;
        self.association = association::status(&self.exe);
        Ok(())
    }

    // -----------------------------------------------------------------------
    // Actions
    // -----------------------------------------------------------------------

    fn apply(&mut self, action: Action) {
        match action {
            Action::Navigate(page) => self.navigate(page),
            Action::Launch(id) => self.launch(&id),
            Action::ToggleFavorite(id) => {
                if let Some(build) = self.library.get_mut(&id) {
                    build.favorite = !build.favorite;
                    self.library_dirty = true;
                }
            }
            Action::SetPreferred(id) => {
                self.settings.preferred_build = Some(id);
                self.refresh_association();
            }
            Action::OpenPath(path) => {
                if let Err(err) = kybos_platform::shell::open_path(&path) {
                    self.toast(Tone::Danger, err.to_string());
                }
            }
            Action::EditLaunch(id) => self.open_editor(id),
            Action::Rename(id, label) => {
                if let Some(build) = self.library.get_mut(&id) {
                    let label = label.trim();
                    build.label = (!label.is_empty()).then(|| label.to_owned());
                    self.library_dirty = true;
                }
            }
            Action::Remove { id, delete_files } => {
                if delete_files {
                    self.delete_build(&id);
                } else {
                    self.forget_build(&id);
                }
            }
            Action::MoveBuild(id) => self.move_build(&id),
            Action::AddFolder => self.add_folder(),
            Action::ScanLibrary => {
                let added = self.library.import_from(&[self.library_dir()]);
                if added.is_empty() {
                    self.toast(Tone::Info, self.t.toast_scan_nothing);
                } else {
                    self.library_dirty = true;
                    let text = fill(
                        self.t.toast_scan_found,
                        &[("count", &added.len().to_string())],
                    );
                    self.toast(Tone::Success, text);
                }
            }
            Action::CheckUpdates => self.start_update_check(true),
            Action::CheckAppRelease => self.start_app_release_check(true),
            Action::OpenAppRelease => self.open_app_release(),
            Action::InstallUpdate(candidate) => self.install_update(&candidate, false),
            Action::Install {
                version,
                artifact,
                checksum_url,
                choose_folder,
            } => {
                let parent = if choose_folder {
                    match rfd::FileDialog::new()
                        .set_title(self.t.dialog_install_folder)
                        .set_directory(self.library_dir())
                        .pick_folder()
                    {
                        Some(folder) => folder,
                        None => return,
                    }
                } else {
                    self.library_dir()
                };
                self.start_install(version, artifact, checksum_url, parent, None, false);
            }
            Action::CancelJob(id) => {
                if let Some(cancel) = self
                    .jobs
                    .iter()
                    .find(|j| j.id == id)
                    .and_then(|j| j.cancel.as_ref())
                {
                    cancel.cancel();
                }
            }
            Action::Terminate(pid) => {
                let monitor = kybos_core::ProcessMonitor::new();
                let stopped = monitor.is_ok_and(|m| m.terminate(pid));
                if !stopped {
                    self.toast(Tone::Danger, self.t.toast_stop_failed);
                }
            }
            Action::RegisterAssociation => match self.register_association() {
                Ok(()) => self.toast(Tone::Success, self.t.toast_association_registered),
                Err(err) => self.toast(Tone::Danger, format!("{err:#}")),
            },
            Action::UnregisterAssociation => {
                match association::unregister() {
                    Ok(()) => self.toast(Tone::Success, self.t.toast_association_removed),
                    Err(err) => self.toast(Tone::Danger, err.to_string()),
                }
                self.association = association::status(&self.exe);
            }
            Action::ChangeLibraryDir => {
                if let Some(dir) = rfd::FileDialog::new()
                    .set_title(self.t.dialog_library_folder)
                    .set_directory(self.library_dir())
                    .pick_folder()
                {
                    let added = self.library.import_from(std::slice::from_ref(&dir));
                    self.library_dirty |= !added.is_empty();
                    self.settings.library_dir = Some(dir);
                }
            }
        }
    }

    fn open_editor(&mut self, id: Option<BuildId>) {
        let (title, options) = match &id {
            Some(build_id) => {
                let Some(build) = self.library.get(build_id) else {
                    return;
                };
                (build.display_name(), build.launch.clone())
            }
            None => (
                self.t.editor_defaults_title.to_owned(),
                Some(self.settings.default_launch.clone()),
            ),
        };
        self.editor = Some(LaunchEditor::new(
            id,
            title,
            options,
            &self.settings.default_launch,
        ));
    }

    fn move_build(&mut self, id: &BuildId) {
        let Some(build) = self.library.get(id).cloned() else {
            return;
        };
        if self.running_count(id) > 0 {
            self.toast(Tone::Warning, self.t.toast_build_running);
            return;
        }
        let Some(parent) = rfd::FileDialog::new()
            .set_title(self.t.dialog_move_folder)
            .set_directory(build.path.parent().unwrap_or(&build.path))
            .pick_folder()
        else {
            return;
        };
        let job = self.services.move_build(build.clone(), parent);
        self.jobs.push(Job {
            id: job,
            kind: JobKind::Move(id.clone()),
            title: fill(self.t.job_move, &[("name", &build.display_name())]),
            stage: JobStage::Writing,
            fraction: None,
            cancel: None,
        });
    }

    fn add_folder(&mut self) {
        let Some(dir) = rfd::FileDialog::new()
            .set_title(self.t.dialog_add_folder)
            .pick_folder()
        else {
            return;
        };
        if self.library.contains_path(&dir) {
            self.toast(Tone::Info, self.t.toast_folder_known);
            return;
        }
        let found = kybos_core::library::detect_build(&dir)
            .map(|d| vec![d])
            .unwrap_or_else(|| kybos_core::library::scan_dir(&dir));
        let mut added = 0usize;
        for detected in found {
            if !self.library.contains_path(&detected.path) {
                self.library.add_detected(detected);
                added += 1;
            }
        }
        if added == 0 {
            self.toast(Tone::Warning, self.t.toast_no_build_in_folder);
        } else {
            self.library_dirty = true;
            let text = fill(self.t.toast_scan_found, &[("count", &added.to_string())]);
            self.toast(Tone::Success, text);
        }
    }

    /// Applies Kybos settings from an imported profile; see [`profiles::launcher_profile`] for the format.
    fn apply_launcher_profile(&mut self, value: &serde_json::Value) {
        match profiles::apply_launcher_profile(value, &mut self.settings, &mut self.library) {
            Ok(()) => self.library_dirty = true,
            Err(err) => log::warn!("cannot apply the Kybos settings of the profile: {err}"),
        }
    }

    // -----------------------------------------------------------------------
    // Persistence and tray
    // -----------------------------------------------------------------------

    fn persist(&mut self) {
        if self.settings != self.saved_settings {
            let old = std::mem::replace(&mut self.saved_settings, self.settings.clone());
            self.on_settings_changed(&old);
            if let Err(err) = save_json(&self.dirs.settings_file(), &self.settings) {
                log::error!("cannot save settings: {err}");
            }
        }
        if self.library_dirty {
            self.library_dirty = false;
            if let Err(err) = save_json(&self.dirs.library_file(), &self.library) {
                log::error!("cannot save the library: {err}");
            }
            match self.shared_builds.lock() {
                Ok(mut guard) => guard.clone_from(&self.library.builds),
                Err(poisoned) => poisoned.into_inner().clone_from(&self.library.builds),
            }
        }
        if self.state_dirty {
            self.state_dirty = false;
            if let Err(err) = save_json(&self.dirs.state_file(), &self.state) {
                log::error!("cannot save the update state: {err}");
            }
        }
    }

    fn on_settings_changed(&mut self, old: &Settings) {
        if old.language != self.settings.language {
            self.t = i18n::strings(self.settings.language);
        }
        if old.theme != self.settings.theme {
            apply_theme(&self.ctx, self.settings.theme);
        }
        if old.autostart != self.settings.autostart
            && let Err(err) = autostart::set_enabled(self.settings.autostart, &self.exe)
        {
            log::warn!("cannot change autostart: {err}");
            self.settings.autostart = old.autostart;
            self.saved_settings.autostart = old.autostart;
            self.toast(Tone::Danger, err.to_string());
        }
        if old.updates.interval_hours != self.settings.updates.interval_hours
            || (!old.updates.enabled && self.settings.updates.enabled)
        {
            self.retry_at = 0;
            self.app_retry_at = 0;
        }
    }

    fn build_tray_model(&self) -> TrayModel {
        let t = self.t;
        let counts = count_by_build(&self.running);
        let label = |build: &InstalledBuild| {
            let running = counts
                .iter()
                .find(|(id, _)| id == &build.id)
                .map_or(0, |(_, n)| *n);
            if running > 0 {
                let suffix = fill(t.tray_running_suffix, &[("count", &running.to_string())]);
                format!("{}  ·  {suffix}", build.display_name())
            } else {
                build.display_name()
            }
        };
        let present: Vec<&InstalledBuild> = self
            .library
            .sorted()
            .into_iter()
            .filter(|b| b.is_present())
            .collect();
        let entry = |b: &&InstalledBuild| TrayBuild {
            id: b.id.clone(),
            label: label(b),
        };
        let updates = self.state.updates.len();
        TrayModel {
            open: t.tray_open.to_owned(),
            favorites_title: t.tray_favorites.to_owned(),
            favorites: present.iter().filter(|b| b.favorite).map(entry).collect(),
            installed_title: t.tray_installed.to_owned(),
            installed: present.iter().map(entry).collect(),
            running: fill(
                t.tray_running,
                &[("count", &self.running.len().to_string())],
            ),
            check: t.tray_check.to_owned(),
            check_app: t.tray_check_app.to_owned(),
            download_app: self.state.app_update.as_ref().map(|update| {
                fill(
                    t.tray_download_app,
                    &[("version", &app_version_text(update.version))],
                )
            }),
            quit: t.tray_quit.to_owned(),
            tooltip: if updates > 0 {
                fill(t.tray_tooltip_updates, &[("count", &updates.to_string())])
            } else {
                "Kybos".to_owned()
            },
        }
    }

    fn sync_tray(&mut self) {
        let Some(tray) = &self.tray else {
            return;
        };
        let model = self.build_tray_model();
        if self.tray_model.as_ref() != Some(&model) {
            tray.update(&model);
            self.tray_model = Some(model);
        }
    }

    // -----------------------------------------------------------------------
    // Shell
    // -----------------------------------------------------------------------

    fn topbar(&mut self, ui: &mut Ui) {
        let p = Palette::of(ui);
        let t = self.t;
        ui.horizontal_centered(|ui| {
            let (rect, _) = ui.allocate_exact_size(vec2(28.0, 28.0), Sense::hover());
            kybos_ui::mark::paint(ui.painter(), rect);
            ui.add_space(space::S3);
            ui.label(Type::DisplayS.rich("Kybos").color(p.ink));
            ui.add_space(space::S3);
            ui.label(Type::Label.rich(t.app_tagline).color(p.ink_3));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = space::S2;
                let check = IconButton::new(Icon::Refresh, t.action_check_updates)
                    .variant(Variant::Ghost)
                    .enabled(!self.checking_updates);
                if ui.add(check).clicked() {
                    self.actions.push(Action::CheckUpdates);
                }
                if self.checking_updates {
                    ui.add(egui::Spinner::new().size(size::ICON_S).color(p.ink_2));
                }
                let pending = self.state.updates.len();
                if pending > 0 {
                    let text = fill(t.badge_updates, &[("count", &pending.to_string())]);
                    if widgets::badge(ui, &text, Tone::Info)
                        .interact(Sense::click())
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .clicked()
                    {
                        self.actions.push(Action::Navigate(Page::Library));
                    }
                }
                if let Some(update) = &self.state.app_update {
                    let text = fill(
                        t.badge_app_update,
                        &[("version", &app_version_text(update.version))],
                    );
                    if widgets::badge(ui, &text, Tone::Signal)
                        .interact(Sense::click())
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .on_hover_text(t.action_open_app_release)
                        .clicked()
                    {
                        self.actions.push(Action::OpenAppRelease);
                    }
                }
                let running = self.running.len();
                if running > 0 {
                    let text = fill(t.badge_running, &[("count", &running.to_string())]);
                    if widgets::badge(ui, &text, Tone::Success)
                        .interact(Sense::click())
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .clicked()
                    {
                        self.actions.push(Action::Navigate(Page::Running));
                    }
                }
            });
        });
    }

    fn sidebar(&mut self, ui: &mut Ui) {
        let p = Palette::of(ui);
        let t = self.t;
        ui.add_space(space::S4);
        ui.label(Type::Label.rich(t.nav_section).color(p.ink_3));
        ui.add_space(space::S2);
        let items = [
            (
                Page::Library,
                Icon::Layers,
                t.nav_library,
                Some(self.library.builds.len()),
            ),
            (Page::Catalog, Icon::Download, t.nav_catalog, None),
            (
                Page::Running,
                Icon::Bolt,
                t.nav_running,
                Some(self.running.len()),
            ),
            (Page::Addons, Icon::Grid, t.nav_addons, None),
            (Page::Profiles, Icon::Box, t.nav_profiles, None),
            (Page::Settings, Icon::Settings, t.nav_settings, None),
        ];
        for (page, icon, label, count) in items {
            let count = count.filter(|n| *n > 0);
            if widgets::nav_item(ui, icon, label, self.page == page, count).clicked() {
                self.navigate(page);
            }
        }
        ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
            ui.add_space(space::S4);
            ui.label(
                Type::Data
                    .rich(concat!("v", env!("CARGO_PKG_VERSION")))
                    .color(p.ink_3),
            );
            ui.add_space(space::S1);
            let folder = self.library_dir().display().to_string();
            ui.add(egui::Label::new(Type::Caption.rich(folder).color(p.ink_2)).truncate());
            ui.label(Type::Label.rich(t.sidebar_library_folder).color(p.ink_3));
            ui.add_space(space::S2);
            let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 8.0), Sense::hover());
            widgets::tick_ruler(ui.painter(), rect, p.line_strong);
        });
    }

    fn jobs_panel(&mut self, ui: &mut Ui) {
        if self.jobs.is_empty() {
            return;
        }
        let t = self.t;
        let head = widgets::Strip {
            left: t.jobs_title,
            right: None,
            tone: Tone::Inverse,
        };
        let mut cancel = None;
        widgets::body(ui, Some(head), space::S4, |ui| {
            let p = Palette::of(ui);
            for job in &self.jobs {
                ui.horizontal(|ui| {
                    ui.label(Type::ControlS.rich(&job.title).color(p.ink));
                    ui.label(Type::Label.rich(stage_label(t, job.stage)).color(p.ink_3));
                    if let Some(fraction) = job.fraction {
                        ui.label(
                            Type::Data
                                .rich(format!("{:.0}%", fraction * 100.0))
                                .color(p.ink_2),
                        );
                    }
                    if job.cancel.is_some() {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let button = Button::ghost(t.action_cancel).size(ControlSize::Small);
                            if ui.add(button).clicked() {
                                cancel = Some(job.id);
                            }
                        });
                    }
                });
                widgets::progress_bar(ui, job.fraction);
                ui.add_space(space::S2);
            }
        });
        if let Some(id) = cancel {
            self.actions.push(Action::CancelJob(id));
        }
        ui.add_space(space::S6);
    }

    fn dialogs(&mut self, ctx: &egui::Context) {
        if let Some(editor) = &mut self.editor {
            match editor.show(ctx, self.t) {
                EditorOutcome::Open => {}
                EditorOutcome::Cancelled => self.editor = None,
                EditorOutcome::Saved { build, options } => {
                    match build {
                        Some(id) => {
                            if let Some(b) = self.library.get_mut(&id) {
                                b.launch = options;
                                self.library_dirty = true;
                            }
                        }
                        None => self.settings.default_launch = options.unwrap_or_default(),
                    }
                    self.editor = None;
                }
            }
        }
        self.library_dialogs(ctx);
        self.running_dialogs(ctx);
    }
}

/// Switches the egui theme to the user's choice.
fn apply_theme(ctx: &egui::Context, theme: ThemePreference) {
    let preference = match theme {
        ThemePreference::System => egui::ThemePreference::System,
        ThemePreference::Light => egui::ThemePreference::Light,
        ThemePreference::Dark => egui::ThemePreference::Dark,
    };
    kybos_ui::theme::apply(ctx, preference);
}

/// Translated name of a job stage.
fn stage_label(t: &Strings, stage: JobStage) -> &'static str {
    match stage {
        JobStage::Preparing => t.stage_preparing,
        JobStage::Downloading => t.stage_downloading,
        JobStage::Extracting => t.stage_extracting,
        JobStage::Writing => t.stage_writing,
    }
}

impl eframe::App for KybosApp {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        while let Ok(event) = self.events.try_recv() {
            self.handle_event(event);
        }
        self.handle_close(ctx);
        self.schedule_updates();
        self.persist();
        self.sync_tray();
        // Keeps the schedule running when nothing else asks for frames.
        ctx.request_repaint_after(Duration::from_secs(60));
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let p = Palette::of(ui);
        egui::Panel::top("kybos-topbar")
            .exact_size(size::TOPBAR)
            .resizable(false)
            .show_separator_line(false)
            .frame(
                Frame::new()
                    .fill(p.plate)
                    .stroke(Stroke::new(border::SEAM, p.line))
                    .inner_margin(Margin::symmetric(20, 0)),
            )
            .show(ui, |ui| self.topbar(ui));
        egui::Panel::left("kybos-sidebar")
            .exact_size(size::SIDEBAR)
            .resizable(false)
            .show_separator_line(false)
            .frame(
                Frame::new()
                    .fill(p.plate)
                    .stroke(Stroke::new(border::SEAM, p.line))
                    .inner_margin(Margin::symmetric(16, 8)),
            )
            .show(ui, |ui| self.sidebar(ui));
        egui::CentralPanel::no_frame()
            .frame(Frame::new().fill(p.canvas))
            .show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        Frame::new().inner_margin(PAGE_MARGIN).show(ui, |ui| {
                            ui.set_max_width(ui.available_width().min(PAGE_MAX_WIDTH));
                            self.jobs_panel(ui);
                            match self.page {
                                Page::Library => self.library_page(ui),
                                Page::Catalog => self.catalog_page(ui),
                                Page::Running => self.running_page(ui),
                                Page::Addons => self.addons_page(ui),
                                Page::Profiles => self.profiles_page(ui),
                                Page::Settings => self.settings_page(ui),
                            }
                        });
                    });
            });
        self.dialogs(&ctx);
        self.toasts.show(&ctx);
        for action in std::mem::take(&mut self.actions) {
            self.apply(action);
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.persist();
    }
}

/// A one-point seam between rows of a body.
fn separator(ui: &mut Ui) {
    let p = Palette::of(ui);
    let (rect, _) =
        ui.allocate_exact_size(vec2(ui.available_width(), border::SEAM), Sense::hover());
    ui.painter().rect_filled(rect, CornerRadius::ZERO, p.line);
}

/// Mono label above a group of controls.
fn section_label(ui: &mut Ui, text: &str) {
    let p = Palette::of(ui);
    ui.label(Type::Label.rich(text).color(p.ink_3));
}

#[cfg(test)]
impl KybosApp {
    /// An app for drawing tests: default settings, an empty library, English strings, no tray and no background work.
    ///
    /// Unlike [`KybosApp::new`], it reads nothing from disk and leaves the autostart entry and the file association alone.
    fn for_tests(ctx: &egui::Context) -> Self {
        let (tx, events) = std::sync::mpsc::channel();
        let settings = Settings::default();
        Self {
            ctx: ctx.clone(),
            dirs: AppDirs::under(std::env::temp_dir().join("kybos-tests")),
            exe: PathBuf::from("kybos"),
            saved_settings: settings.clone(),
            settings_view: SettingsView::new(&settings),
            settings,
            library: Library::default(),
            library_dirty: false,
            state: State::default(),
            state_dirty: false,
            t: &i18n::EN,
            page: Page::Library,
            events,
            services: Services::new(tx, Waker::default()),
            shared_builds: Arc::default(),
            tray: None,
            tray_model: None,
            toasts: widgets::Toasts::default(),
            running: Vec::new(),
            jobs: Vec::new(),
            actions: Vec::new(),
            checking_updates: false,
            retry_at: 0,
            checking_app_release: false,
            app_retry_at: 0,
            association: AssociationStatus::Unknown,
            quitting: false,
            catalog: CatalogView::default(),
            library_view: LibraryView::default(),
            running_view: RunningView::default(),
            addons_view: AddonsView::default(),
            profiles: ProfilesView::default(),
            editor: None,
        }
    }
}

/// Drawing parts of the window without a window, for layout tests.
#[cfg(test)]
mod testing {
    use std::collections::{HashMap, HashSet};

    use egui::{Id, Pos2, RawInput, Rect, Ui, WidgetRect, WidgetRects, vec2};
    use kybos_ui::tokens::{border, size};

    use super::{PAGE_MARGIN, PAGE_MAX_WIDTH};

    /// Width of the page column in a window `window` points wide: the window less the sidebar and the page margins, at most [`PAGE_MAX_WIDTH`].
    pub(super) fn page_width(window: f32) -> f32 {
        (window - size::SIDEBAR - PAGE_MARGIN.sum().x).min(PAGE_MAX_WIDTH)
    }

    /// Width inside a [`kybos_ui::widgets::body`] with `padding` on a page `page` points wide.
    pub(super) fn body_width(page: f32, padding: f32) -> f32 {
        page - 2.0 * (border::SEAM + padding)
    }

    /// What one pass of [`draw`] left on the screen.
    pub(super) struct Drawn {
        /// Rect the column's contents took.
        pub(super) used: Rect,
        /// Pairs of widgets whose rects overlap although neither widget holds the other.
        pub(super) overlaps: Vec<(Rect, Rect)>,
    }

    /// Runs one pass of `ctx` that draws `add_contents` into a column `width` points wide at the top left of a large screen.
    pub(super) fn draw(
        ctx: &egui::Context,
        width: f32,
        mut add_contents: impl FnMut(&mut Ui),
    ) -> Drawn {
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(2000.0, 1200.0));
        let mut used = Rect::NOTHING;
        let mut output = ctx.run_ui(
            RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            |ui| {
                ui.allocate_ui(vec2(width, screen.height()), |ui| {
                    ui.set_max_width(width);
                    add_contents(ui);
                    used = ui.min_rect();
                });
            },
        );
        // There is no renderer to upload the font atlas to.
        output.textures_delta.clear();
        let overlaps = ctx.viewport(|viewport| overlapping_widgets(&viewport.prev_pass.widgets));
        Drawn { used, overlaps }
    }

    /// Pairs of widgets in one layer whose rects overlap although neither widget holds the other.
    ///
    /// A widget holds the widgets of the `Ui`s inside it and, as a frame does, the widgets of a `Ui` beside it that it covers while having no widgets of its own.
    fn overlapping_widgets(widgets: &WidgetRects) -> Vec<(Rect, Rect)> {
        let all: Vec<&WidgetRect> = widgets.layers().flat_map(|(_, rects)| rects).collect();
        // A root widget names itself as its parent.
        let parents: HashMap<Id, Id> = all.iter().map(|w| (w.id, w.parent_id)).collect();
        let containers: HashSet<Id> = all
            .iter()
            .filter(|w| w.parent_id != w.id)
            .map(|w| w.parent_id)
            .collect();
        // A frame allocates its background after it has drawn its contents into a child `Ui`, so the background is a sibling of that `Ui`, not its parent.
        let mut backgrounds: HashMap<Id, Id> = HashMap::new();
        for background in all.iter().filter(|w| !containers.contains(&w.id)) {
            for content in all.iter().filter(|w| {
                w.id != background.id
                    && w.parent_id == background.parent_id
                    && containers.contains(&w.id)
                    && background.rect.contains_rect(w.rect)
            }) {
                backgrounds.insert(content.id, background.id);
            }
        }
        let holds = |outer: Id, mut inner: Id| loop {
            if backgrounds.get(&inner) == Some(&outer) {
                return true;
            }
            match parents.get(&inner) {
                Some(&parent) if parent != inner => {
                    if parent == outer {
                        return true;
                    }
                    inner = parent;
                }
                _ => return false,
            }
        };
        let mut pairs = Vec::new();
        for (_, rects) in widgets.layers() {
            for (index, a) in rects.iter().enumerate() {
                for b in &rects[index + 1..] {
                    let shared = a.rect.intersect(b.rect);
                    if shared.width() > 0.5
                        && shared.height() > 0.5
                        && !holds(a.id, b.id)
                        && !holds(b.id, a.id)
                    {
                        pairs.push((a.rect, b.rect));
                    }
                }
            }
        }
        pairs
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release(version: Version) -> AppRelease {
        AppRelease {
            version,
            url: format!("https://github.com/Ars-Mond/Kybos/releases/tag/v{version}"),
        }
    }

    #[test]
    fn running_version_is_the_package_version() {
        assert_eq!(app_version_text(app_version()), env!("CARGO_PKG_VERSION"));
    }

    #[test]
    fn kybos_versions_keep_their_patch_number() {
        assert_eq!(app_version_text(Version::new(0, 3, 0)), "0.3.0");
        assert_eq!(app_version_text(Version::new(1, 0, 2)), "1.0.2");
    }

    #[test]
    fn newer_release_is_kept_and_announced_once() {
        let ctx = egui::Context::default();
        let mut app = KybosApp::for_tests(&ctx);
        let newer = release(Version::new(99, 0, 0));
        app.on_app_release(Ok(newer.clone()), false);
        assert_eq!(
            app.state.app_update,
            Some(AppUpdate {
                version: newer.version,
                url: newer.url.clone(),
            })
        );
        assert!(app.state.last_app_check.is_some());
        assert_eq!(app.toasts.len(), 1);
        // A scheduled check that finds the same release again stays quiet; one the user asked for answers.
        app.on_app_release(Ok(newer.clone()), false);
        assert_eq!(app.toasts.len(), 1);
        app.on_app_release(Ok(newer), true);
        assert_eq!(app.toasts.len(), 2);
        assert_eq!(
            app.build_tray_model().download_app.as_deref(),
            Some("Download Kybos 99.0.0")
        );
    }

    #[test]
    fn running_release_clears_the_found_one() {
        let ctx = egui::Context::default();
        let mut app = KybosApp::for_tests(&ctx);
        app.state.app_update = Some(AppUpdate {
            version: Version::new(99, 0, 0),
            url: String::new(),
        });
        app.on_app_release(Ok(release(app_version())), false);
        assert_eq!(app.state.app_update, None);
        assert!(app.toasts.is_empty(), "a scheduled check stays quiet");
        assert_eq!(app.build_tray_model().download_app, None);
        app.on_app_release(Ok(release(app_version())), true);
        assert_eq!(
            app.toasts.len(),
            1,
            "a manual check reports the latest version"
        );
    }

    #[test]
    fn failed_release_check_is_retried_later() {
        let ctx = egui::Context::default();
        let mut app = KybosApp::for_tests(&ctx);
        app.on_app_release(Err("offline".to_owned()), false);
        assert!(app.app_retry_at > 0);
        assert_eq!(app.state.last_app_error.as_deref(), Some("offline"));
        assert!(app.toasts.is_empty());
        app.on_app_release(Err("offline".to_owned()), true);
        assert_eq!(app.toasts.len(), 1);
    }
}
