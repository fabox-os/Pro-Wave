//! What the update window of either interface shows and does: the check, the download and the
//! choices offered. The interface draws [`Stage`] and calls back.
use super::helper::{
    due_for_automatic_check, launch_helper, skip_version, skipped_version, take_helper_error,
};
use super::install::{stage, Plan, Progress, Staged};
use super::release::{fetch_latest, set_version, Release};
use crate::i18n::{tr, trf};
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::sync::Arc;

type CheckResult = Result<Option<Release>, String>;

/// Where an update stands.
pub enum Stage {
    Idle,
    Checking(Receiver<CheckResult>),
    Available(Release),
    Installing(Release, Arc<Progress>, Receiver<Result<Staged, String>>),
    /// Downloaded and checked: waiting for the user to close Pro Wave and update.
    Ready(Release, Plan),
    /// Downloaded and checked, to be installed by hand.
    Saved(Release, PathBuf, String),
    UpToDate,
    Failed(String),
}

pub struct Updater {
    stage: Stage,
    /// The check was asked for by the user (Help > Check for Updates…): say so when there is
    /// nothing new or it failed.
    manual: bool,
    /// The version of the running program.
    version: &'static str,
    /// Whether this program is one a release file can replace. Without it, an update is only
    /// announced, with the button to the download page.
    installs: bool,
}

impl Updater {
    pub fn new(version: &'static str, installs: bool) -> Self {
        set_version(version);
        Self {
            stage: Stage::Idle,
            manual: false,
            version,
            installs,
        }
    }

    pub fn version(&self) -> &'static str {
        self.version
    }

    pub fn stage(&self) -> &Stage {
        &self.stage
    }

    /// Whether a background thread is at work, so that [`Updater::poll`] must be called again.
    pub fn busy(&self) -> bool {
        matches!(self.stage, Stage::Checking(_) | Stage::Installing(..))
    }

    /// Whether there is something to show in the update window.
    pub fn shown(&self) -> bool {
        !matches!(self.stage, Stage::Idle | Stage::Checking(_))
    }

    /// At startup: say what went wrong if the last update could not be installed, otherwise
    /// do the automatic check.
    pub fn check_at_startup(&mut self) {
        if !self.report_failed_install() && super::helper::auto_enabled() {
            self.check_if_due();
        }
    }

    /// Says what went wrong if the last update could not be installed. Returns whether it did.
    pub fn report_failed_install(&mut self) -> bool {
        let error = take_helper_error();
        let failed = error.is_some();
        if let Some(error) = error {
            self.stage = Stage::Failed(error);
        }
        failed
    }

    /// The automatic check, unless one was made a short while ago.
    fn check_if_due(&mut self) {
        if due_for_automatic_check() {
            self.start_check(false);
        }
    }

    /// Looks for a newer release on a background thread.
    pub fn start_check(&mut self, manual: bool) {
        if self.busy() {
            return;
        }
        let (tx, rx) = channel();
        self.manual = manual;
        self.stage = Stage::Checking(rx);
        let (version, installs) = (self.version, self.installs);
        let spawned = std::thread::Builder::new()
            .name("prowave-update-check".into())
            .spawn(move || {
                let _ = tx.send(fetch_latest(version, installs));
            });
        if let Err(e) = spawned {
            self.stage = Stage::Failed(e.to_string());
        }
    }

    /// Downloads `release` and gets it ready.
    pub fn start_install(&mut self, release: Release) {
        let progress = Arc::new(Progress::default());
        let (tx, rx) = channel();
        let (job_release, job_progress) = (release.clone(), progress.clone());
        let spawned = std::thread::Builder::new()
            .name("prowave-update-install".into())
            .spawn(move || {
                let _ = tx.send(stage(&job_release, &job_progress));
            });
        self.stage = match spawned {
            Ok(_) => Stage::Installing(release, progress, rx),
            Err(e) => Stage::Failed(e.to_string()),
        };
    }

    /// Moves the check or the download along.
    pub fn poll(&mut self) {
        match &self.stage {
            Stage::Checking(rx) => match rx.try_recv() {
                Ok(Ok(Some(release))) => {
                    // A version the user skipped is not offered again by the automatic check.
                    self.stage = if !self.manual
                        && skipped_version().as_deref() == Some(release.version.as_str())
                    {
                        Stage::Idle
                    } else {
                        Stage::Available(release)
                    };
                }
                Ok(Ok(None)) => {
                    self.stage = if self.manual {
                        Stage::UpToDate
                    } else {
                        Stage::Idle
                    };
                }
                Ok(Err(e)) => {
                    // The automatic check stays quiet when there is no network.
                    self.stage = if self.manual {
                        Stage::Failed(e)
                    } else {
                        Stage::Idle
                    };
                }
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => self.stage = Stage::Idle,
            },
            Stage::Installing(release, _, rx) => match rx.try_recv() {
                Ok(Ok(Staged::Ready(plan))) => self.stage = Stage::Ready(release.clone(), plan),
                Ok(Ok(Staged::Saved { path, command })) => {
                    self.stage = Stage::Saved(release.clone(), path, command);
                }
                Ok(Err(e)) => self.stage = Stage::Failed(e),
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => {
                    self.stage = Stage::Failed("the update stopped".into());
                }
            },
            _ => {}
        }
    }

    /// Later and Close. A download under way is not dropped.
    pub fn dismiss(&mut self) {
        if !matches!(self.stage, Stage::Installing(..)) {
            self.stage = Stage::Idle;
        }
    }

    /// Skip this version: the automatic check will not offer it again.
    pub fn skip(&mut self, version: &str) {
        skip_version(version);
        self.stage = Stage::Idle;
    }

    /// Close and update: starts the helper. Returns whether it started, in which case the
    /// caller closes the program.
    pub fn launch(&mut self) -> bool {
        let Stage::Ready(_, plan) = &self.stage else {
            return false;
        };
        match launch_helper(plan) {
            Ok(()) => true,
            Err(e) => {
                self.stage = Stage::Failed(e);
                false
            }
        }
    }
}

/// What the window says while a release is downloaded and checked, and how far it is, 0 to 1.
pub fn progress_text(progress: &Progress) -> (String, f32) {
    let step = progress.step.load(Ordering::Relaxed);
    let done = progress.done.load(Ordering::Relaxed) as f32;
    let total = progress.total.load(Ordering::Relaxed).max(1) as f32;
    let (text, fraction) = match step {
        0 => (
            trf("Downloading… {}%", &[&((done / total * 100.0) as u32)]),
            done / total,
        ),
        1 => (tr("Checking the download…").to_string(), 1.0),
        _ => (tr("Preparing…").to_string(), 1.0),
    };
    (text, fraction.clamp(0.0, 1.0))
}

/// Release notes as plain text: no Markdown marks.
pub fn clean_notes(notes: &str) -> String {
    notes
        .lines()
        .map(|l| l.trim_start_matches('#').trim().replace("**", ""))
        .collect::<Vec<_>>()
        .join("\n")
}
