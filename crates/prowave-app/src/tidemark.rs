//! Tidemark: recovery copies of a project with unsaved changes, so a crash or a power cut does
//! not lose the work.
//!
//! Every run has a session folder, `<settings folder>/tidemark/<time>-<process>/`:
//!
//! ```text
//! lock          held (with a file lock) while the program runs; the system lets go of it when
//!               the process ends, however it ends
//! copy.json     the recovery copy: the project document, its audio regions naming their files
//! about.json    the project's name and file, when the copy was written, and where each audio
//!               file of the document is on disk
//! ```
//!
//! While the project has unsaved changes a copy is written every two minutes, by a thread of
//! its own. It holds no audio: the audio stays where it is (the folder of this run's recordings
//! and of the audio unpacked from the project files it opened, or wherever an imported file
//! is), so writing a copy is quick however long the project is. The copy is never the user's
//! project file. Saving the project, or starting another, removes the copy; closing the
//! window with unsaved changes asks first, and removes the folder whichever way it is
//! answered. A folder left behind by a run that did not end that way (a crash) is offered at
//! the next start: Recover opens it as an unsaved project of the file it belonged to, Discard
//! deletes it with its recordings.
use crate::egui_edge::ContextWaker;
use crate::file_commands::{self, FileCmd};
use crate::i18n::{tr, trf};
use crate::waker::Waker;
use crate::{project_io, App};
use prowave_project::{MediaFile, ProjectDoc};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::thread::JoinHandle;
use std::time::Duration;
use web_time::{Instant, SystemTime, UNIX_EPOCH};

/// How often a project with unsaved changes gets a new recovery copy.
pub const EVERY: Duration = Duration::from_secs(120);
/// How long a copy that is due waits while it cannot be written (a recording is running, the
/// copy before it is still being written).
const RETRY: Duration = Duration::from_secs(5);
/// A recovery copy older than this is deleted instead of being offered.
const MAX_AGE: Duration = Duration::from_secs(30 * 24 * 3600);

const LOCK: &str = "lock";
const DOC: &str = "copy.json";
const META: &str = "about.json";

/// `<settings folder>/tidemark` (tests: a folder of their own in the temp folder).
pub fn root() -> PathBuf {
    if cfg!(test) {
        return std::env::temp_dir().join(format!("prowave-tidemark-test-{}", std::process::id()));
    }
    crate::recent_files::config_dir().map_or_else(
        || crate::host::temp_dir().join("prowave-tidemark"),
        |d| d.join("tidemark"),
    )
}

/// What `about.json` holds.
#[derive(Serialize, Deserialize, Default, Clone, Debug, PartialEq)]
#[serde(default)]
struct Meta {
    name: String,
    /// The project file the copy belongs to (`None`: never saved).
    original: Option<PathBuf>,
    /// When the copy was written, in seconds since 1970.
    written: u64,
    /// The folder of the media this run extracted or recorded (`<temp>/prowave-media/<pid>`).
    media_dir: Option<PathBuf>,
    /// Where each audio path of the document (`media/…`) is on disk.
    media: Vec<(String, PathBuf)>,
}

/// What is written to the session folder: the document and its description.
pub struct Snapshot {
    doc: ProjectDoc,
    meta: Meta,
}

fn unix_secs(t: SystemTime) -> u64 {
    t.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// The copy of `doc` (its `media` as `to_doc` lists them), belonging to `original`.
fn snapshot(name: &str, doc: ProjectDoc, media: &[MediaFile], original: Option<&Path>) -> Snapshot {
    Snapshot {
        doc,
        meta: Meta {
            name: name.to_string(),
            original: original.map(Path::to_path_buf),
            written: unix_secs(SystemTime::now()),
            media_dir: Some(project_io::session_media_dir()),
            media: media
                .iter()
                .map(|m| (m.zip_path.clone(), m.source.clone()))
                .collect(),
        },
    }
}

/// Writes `bytes` to `path` through a file beside it, so a crash while writing leaves the old
/// file, not half of the new one.
fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, path)
}

/// Writes the copy into `dir`. The description goes first: a crash between the two files
/// leaves a document with a description that is at most a little newer, never older.
fn write(dir: &Path, snap: &Snapshot) -> std::io::Result<()> {
    let meta = serde_json::to_vec(&snap.meta)?;
    let doc = serde_json::to_vec(&snap.doc)?;
    write_atomic(&dir.join(META), &meta)?;
    write_atomic(&dir.join(DOC), &doc)
}

/// Removes the copy from `dir` (the folder stays: the run goes on).
fn clear_copy(dir: &Path) {
    for name in [DOC, META] {
        let _ = std::fs::remove_file(dir.join(name));
    }
}

/// One run's folder, locked while the run lasts.
struct Session {
    dir: PathBuf,
    /// Holds the file lock on `lock`.
    _lock: File,
}

impl Session {
    /// Makes a new folder in `root` and locks it.
    fn start(root: &Path) -> std::io::Result<Self> {
        std::fs::create_dir_all(root)?;
        let base = format!(
            "{}-{}",
            unix_secs(SystemTime::now()),
            crate::host::process_id()
        );
        let mut n = 0;
        loop {
            let name = if n == 0 {
                base.clone()
            } else {
                format!("{base}-{n}")
            };
            let dir = root.join(name);
            match std::fs::create_dir(&dir) {
                Ok(()) => {
                    let lock = File::create(dir.join(LOCK))?;
                    lock.try_lock().map_err(std::io::Error::from)?;
                    return Ok(Self { dir, _lock: lock });
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists && n < 100 => n += 1,
                Err(e) => return Err(e),
            }
        }
    }
}

/// Whether a running program holds `dir`'s lock.
fn is_live(dir: &Path) -> bool {
    let Ok(file) = std::fs::OpenOptions::new().write(true).open(dir.join(LOCK)) else {
        return false;
    };
    // Getting the lock means nobody else holds it; it is let go of when `file` is dropped.
    file.try_lock().is_err()
}

/// A recovery copy found at start.
#[derive(Clone, Debug)]
pub struct Candidate {
    dir: PathBuf,
    pub name: String,
    original: Option<PathBuf>,
    written: SystemTime,
    meta: Meta,
}

fn read_meta(dir: &Path) -> Option<Meta> {
    serde_json::from_slice(&std::fs::read(dir.join(META)).ok()?).ok()
}

/// Deletes a session folder and the media folder of the run it belonged to, when that folder
/// is one of the media folders in the temp folder (what a damaged description says is not
/// trusted any further).
fn remove_session(dir: &Path, meta: Option<&Meta>) {
    let media_root = project_io::media_root();
    if let Some(media) = meta.and_then(|m| m.media_dir.as_ref()) {
        if media.parent() == Some(media_root.as_path()) && *media != project_io::session_media_dir()
        {
            let _ = std::fs::remove_dir_all(media);
        }
    }
    let _ = std::fs::remove_dir_all(dir);
}

/// The copies left behind by runs that are over, newest first. A folder with nothing to offer
/// (no copy, a copy too old, or one nobody can read) is deleted; one whose run is still going
/// (another Pro Wave) is left alone, as is `own`.
fn sweep(root: &Path, own: Option<&Path>, now: SystemTime) -> Vec<Candidate> {
    let Ok(entries) = std::fs::read_dir(root) else {
        return Vec::new();
    };
    let mut found = Vec::new();
    for e in entries.flatten() {
        let dir = e.path();
        if !dir.is_dir() || own == Some(dir.as_path()) || is_live(&dir) {
            continue;
        }
        let meta = read_meta(&dir);
        let written = meta
            .as_ref()
            .map(|m| UNIX_EPOCH + Duration::from_secs(m.written));
        let fresh = written
            .and_then(|w| now.duration_since(w).ok())
            .is_some_and(|age| age < MAX_AGE);
        match meta {
            Some(meta) if fresh && dir.join(DOC).is_file() => found.push(Candidate {
                name: meta.name.clone(),
                original: meta.original.clone(),
                written: written.unwrap_or(now),
                meta,
                dir,
            }),
            meta => remove_session(&dir, meta.as_ref()),
        }
    }
    found.sort_by_key(|c| std::cmp::Reverse(c.written));
    found
}

/// The media folders in the temp folder that recovery copies need, so the cleanup of old
/// media at start leaves them alone.
pub fn protected_media_dirs(root: &Path) -> Vec<PathBuf> {
    let media_root = project_io::media_root();
    let mut keep = Vec::new();
    let Ok(entries) = std::fs::read_dir(root) else {
        return keep;
    };
    for e in entries.flatten() {
        let Some(meta) = read_meta(&e.path()) else {
            continue;
        };
        let sources = meta.media.iter().map(|(_, source)| source.as_path());
        for path in sources.chain(meta.media_dir.as_deref()) {
            // `<media root>/<run>/…`: the run's folder.
            let Ok(rest) = path.strip_prefix(&media_root) else {
                continue;
            };
            if let Some(run) = rest.components().next() {
                keep.push(media_root.join(run));
            }
        }
    }
    keep.sort();
    keep.dedup();
    keep
}

/// Opens the copy `c`: the project, and warnings about audio that is gone.
fn open(c: &Candidate, waker: &Waker) -> Result<(crate::model::Project, Vec<String>), String> {
    let bytes = std::fs::read(c.dir.join(DOC)).map_err(|e| e.to_string())?;
    let doc: ProjectDoc = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    let files: HashMap<&str, &Path> = c
        .meta
        .media
        .iter()
        .map(|(zip, source)| (zip.as_str(), source.as_path()))
        .collect();
    // An audio path the description does not list resolves to nothing readable.
    let resolve = |zip: &str| {
        files
            .get(zip)
            .map_or_else(|| c.dir.join("missing").join(zip), |p| p.to_path_buf())
    };
    let (mut project, warnings) = project_io::from_doc_by(&doc, &resolve, waker);
    project.name.clone_from(&c.name);
    Ok((project, warnings))
}

/// "Wall clock" text of a time, in UTC (the platforms' local time zones are not read: the
/// question is only there to tell two copies apart).
pub(crate) fn time_text(t: SystemTime) -> String {
    let secs = unix_secs(t) as i64;
    let (days, rest) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    // Civil date from days since 1970 (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02} {:02}:{:02} UTC",
        rest / 3600,
        rest % 3600 / 60
    )
}

pub struct Tidemark {
    /// Off in runs that measure or draw pictures, which leave the user's folders alone.
    on: bool,
    session: Option<Session>,
    /// When the next copy is due.
    next: Instant,
    /// The copy being written: how long it took, or why it failed.
    writer: Option<JoinHandle<Result<Duration, String>>>,
    /// Recovery copies found at start that are still to be offered, newest first.
    pub offers: Vec<Candidate>,
    /// The window may close without the "save changes?" question: it was answered.
    pub quit_confirmed: bool,
    /// The run ends the way it should: when this is dropped, the session folder goes with it.
    finished: bool,
}

impl Tidemark {
    /// No copies are written and none are offered.
    pub fn off() -> Self {
        Self {
            on: false,
            session: None,
            next: Instant::now() + EVERY,
            writer: None,
            offers: Vec::new(),
            quit_confirmed: false,
            finished: false,
        }
    }

    /// Starts this run's session folder and collects the copies earlier runs left.
    pub fn start() -> Self {
        Self::start_in(&root())
    }

    fn start_in(root: &Path) -> Self {
        let session = match Session::start(root) {
            Ok(s) => Some(s),
            Err(e) => {
                tracing::warn!("no session folder for recovery copies: {e}");
                None
            }
        };
        let own = session.as_ref().map(|s| s.dir.clone());
        let mut me = Self::off();
        me.on = session.is_some();
        me.offers = sweep(root, own.as_deref(), SystemTime::now());
        me.session = session;
        me
    }

    fn dir(&self) -> Option<&Path> {
        self.session.as_ref().map(|s| s.dir.as_path())
    }

    /// Waits for the copy being written, if any.
    fn wait(&mut self) {
        let Some(writer) = self.writer.take() else {
            return;
        };
        match writer.join() {
            Ok(Ok(took)) => tracing::debug!("recovery copy written in {took:?}"),
            Ok(Err(e)) => tracing::warn!("the recovery copy could not be written: {e}"),
            Err(_) => tracing::warn!("the recovery copy's thread ended early"),
        }
    }
}

impl Drop for Tidemark {
    /// A clean end removes the session folder. A crash (a panic unwinding to here, or the
    /// process ending some other way, which never gets here) leaves it for the next start.
    fn drop(&mut self) {
        self.wait();
        if self.finished && !std::thread::panicking() {
            if let Some(session) = self.session.take() {
                let dir = session.dir.clone();
                drop(session);
                let _ = std::fs::remove_dir_all(dir);
            }
        }
    }
}

impl App {
    /// Whether the project has changes that are not saved.
    fn has_unsaved_changes(&self) -> bool {
        file_commands::content(&self.project) != self.saved
    }

    /// Every frame: writes a recovery copy when one is due, and asks to be drawn again when
    /// the next one is.
    pub fn tidemark_tick(&mut self, ctx: &egui::Context) {
        if !self.tidemark.on {
            return;
        }
        if self
            .tidemark
            .writer
            .as_ref()
            .is_some_and(|w| w.is_finished())
        {
            self.tidemark.wait();
        }
        let now = Instant::now();
        if now < self.tidemark.next {
            ctx.request_repaint_after(self.tidemark.next - now);
            return;
        }
        // Not over a copy still being written, not while a take is being recorded (its file
        // is not whole yet), and not before the copies found at start have been answered.
        let busy = self.tidemark.writer.is_some()
            || self.ui.rec.active()
            || self.ui.audio_rec.active()
            || !self.tidemark.offers.is_empty();
        let wait = if busy {
            RETRY
        } else {
            self.tidemark_write();
            EVERY
        };
        self.tidemark.next = now + wait;
        ctx.request_repaint_after(wait);
    }

    /// Starts writing a recovery copy of the project as it is now, when it has unsaved
    /// changes; without any, a copy from before is removed: there is nothing to recover.
    fn tidemark_write(&mut self) {
        self.tidemark.wait();
        let Some(dir) = self.tidemark.dir().map(Path::to_path_buf) else {
            return;
        };
        let (doc, media) = file_commands::content_with_media(&self.project);
        if doc == self.saved {
            clear_copy(&dir);
            return;
        }
        let snap = snapshot(&self.project.name, doc, &media, self.path.as_deref());
        let job = move || {
            let started = Instant::now();
            write(&dir, &snap)
                .map(|()| started.elapsed())
                .map_err(|e| e.to_string())
        };
        match std::thread::Builder::new()
            .name("tidemark-writer".into())
            .spawn(job)
        {
            Ok(writer) => self.tidemark.writer = Some(writer),
            Err(e) => tracing::warn!("the recovery copy could not be written: {e}"),
        }
    }

    /// The project was saved, or another one took its place: its recovery copy goes, and the
    /// two minutes start again.
    pub fn tidemark_drop(&mut self) {
        if !self.tidemark.on {
            return;
        }
        self.tidemark.wait();
        if let Some(dir) = self.tidemark.dir() {
            clear_copy(dir);
        }
        self.tidemark.next = Instant::now() + EVERY;
    }

    /// The window was asked to close (its close button, Quit): with unsaved changes the close
    /// is held back and the "save changes?" question is asked first.
    pub fn handle_close_request(&mut self, ctx: &egui::Context) {
        if !self.tidemark.on || !ctx.input(|i| i.viewport().close_requested()) {
            return;
        }
        if self.tidemark.quit_confirmed || !self.has_unsaved_changes() {
            self.tidemark.finished = true;
        } else {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.ui.ask_save = Some(FileCmd::Quit);
            ctx.request_repaint();
        }
    }

    /// The question about a recovery copy found at start. It has no Cancel: Escape or a click
    /// beside it leaves it open.
    pub fn show_recover_prompt(&mut self, ctx: &egui::Context) {
        let Some(c) = self.tidemark.offers.first().cloned() else {
            return;
        };
        let mut answer = None;
        egui::Modal::new(egui::Id::unique(("tidemark", "recover_prompt"))).show(ctx, |ui| {
            ui.set_width(380.0);
            ui.heading("Pro Wave");
            ui.add_space(6.0);
            ui.label(trf(
                "Recover the project \"{}\" as it was on {}?",
                &[&c.name, &time_text(c.written)],
            ));
            ui.label(tr(
                "If you discard it, the recovery copy and its recordings are deleted.",
            ));
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if ui.button(tr("Discard")).clicked() {
                    answer = Some(false);
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button(tr("Recover")).clicked() {
                        answer = Some(true);
                    }
                });
            });
        });
        match answer {
            Some(true) => {
                self.recover(&c, ctx);
                // One project at a time: the other copies are offered at the next start.
                self.tidemark.offers.clear();
            }
            Some(false) => {
                remove_session(&c.dir, Some(&c.meta));
                self.tidemark.offers.remove(0);
            }
            None => return,
        }
        ctx.request_repaint();
    }

    /// Opens the recovery copy `c` as the project: unsaved, and with the file it belongs to as
    /// its own, so Save writes there. This run writes its own copy of it at once, and the old
    /// folder goes only after that.
    fn recover(&mut self, c: &Candidate, ctx: &egui::Context) {
        match open(c, &ctx.waker()) {
            Ok((project, warnings)) => {
                self.replace(project, c.original.clone());
                // Not what any file holds: unsaved until it is saved.
                self.saved = ProjectDoc::default();
                if !warnings.is_empty() {
                    self.ui.status = Some(trf("missing media: {}", &[&warnings.join(", ")]));
                }
                self.tidemark_write();
                self.tidemark.wait();
                let written = self.tidemark.dir().is_some_and(|d| d.join(DOC).is_file());
                if written {
                    // Its folder of audio stays: the new copy names its files.
                    let _ = std::fs::remove_dir_all(&c.dir);
                }
            }
            Err(e) => {
                let copy = c.dir.join(DOC);
                self.ui.status = Some(trf("cannot open {}: {}", &[&copy.display(), &e]));
            }
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::file_commands::tests::app;
    use crate::model::Project;

    /// An app whose recovery copies go to a new session folder in `root`.
    fn app_in(root: &Path) -> App {
        let mut a = app();
        a.tidemark = Tidemark::start_in(root);
        a
    }

    fn tick_when_due(a: &mut App, ctx: &egui::Context) {
        a.tidemark.next = Instant::now();
        a.tidemark_tick(ctx);
        a.tidemark.wait();
    }

    fn copy_of(a: &App) -> PathBuf {
        a.tidemark.dir().unwrap().join(DOC)
    }

    #[test]
    fn a_copy_is_written_only_while_there_are_unsaved_changes() {
        let root = tempfile::tempdir().unwrap();
        let ctx = egui::Context::default();
        let mut a = app_in(root.path());
        let copy = copy_of(&a);

        tick_when_due(&mut a, &ctx);
        assert!(!copy.exists(), "nothing changed: no copy");

        a.project.tempo = 97.0;
        // Not due yet: two minutes have not passed.
        a.tidemark_tick(&ctx);
        a.tidemark.wait();
        assert!(!copy.exists());
        tick_when_due(&mut a, &ctx);
        assert!(copy.is_file());
        assert!(a.has_unsaved_changes(), "a recovery copy is not a save");
        assert_eq!(a.path, None);

        // The change is taken back: nothing to recover, the copy goes.
        a.project.tempo = Project::demo().tempo;
        tick_when_due(&mut a, &ctx);
        assert!(!copy.exists());
    }

    #[test]
    fn the_copy_never_touches_the_projects_own_file_and_goes_when_it_is_saved() {
        let root = tempfile::tempdir().unwrap();
        let projects = tempfile::tempdir().unwrap();
        let ctx = egui::Context::default();
        let mut a = app_in(root.path());
        assert!(a.save_to(&projects.path().join("Song")));
        let file = projects.path().join("Song.prowave");
        let before = std::fs::read(&file).unwrap();

        a.project.tempo = 61.0;
        tick_when_due(&mut a, &ctx);
        let copy = copy_of(&a);
        assert!(copy.is_file());
        assert_eq!(std::fs::read(&file).unwrap(), before);
        assert_eq!(a.path.as_deref(), Some(file.as_path()));

        assert!(a.save_to(&file));
        assert!(!copy.exists(), "saved: nothing left to recover");
    }

    #[test]
    fn no_copy_is_written_before_the_offers_found_at_start_are_answered() {
        let root = tempfile::tempdir().unwrap();
        let ctx = egui::Context::default();
        let mut a = app_in(root.path());
        a.project.tempo = 97.0;
        a.tidemark.offers.push(Candidate {
            dir: root.path().join("gone"),
            name: "Other".into(),
            original: None,
            written: SystemTime::now(),
            meta: Meta::default(),
        });
        tick_when_due(&mut a, &ctx);
        assert!(!copy_of(&a).exists());
        assert!(a.tidemark.next < Instant::now() + RETRY + Duration::from_secs(1));
    }

    #[test]
    fn a_crashed_runs_copy_is_recovered_as_an_unsaved_project_of_the_original_file() {
        let root = tempfile::tempdir().unwrap();
        let projects = tempfile::tempdir().unwrap();
        let ctx = egui::Context::default();
        let mut a = app_in(root.path());
        assert!(a.save_to(&projects.path().join("Song")));
        let file = projects.path().join("Song.prowave");
        a.project.tempo = 61.0;
        tick_when_due(&mut a, &ctx);
        let crashed_dir = a.tidemark.dir().unwrap().to_path_buf();
        // The crash: the process ends without a clean exit (`finished` stays false), and
        // the system lets go of the lock.
        drop(a);
        assert!(crashed_dir.join(DOC).is_file(), "the copy is left behind");

        let mut b = app_in(root.path());
        assert_eq!(b.tidemark.offers.len(), 1, "the copy is offered");
        let offer = b.tidemark.offers[0].clone();
        assert_eq!(offer.name, "Song");

        // Drawing the question (nobody clicks) keeps it open.
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            b.show_recover_prompt(ui.ctx())
        });
        out.textures_delta.clear();
        assert_eq!(b.tidemark.offers.len(), 1);

        b.recover(&offer, &ctx);
        assert_eq!(b.project.tempo, 61.0);
        assert_eq!(b.project.name, "Song");
        assert_eq!(
            b.path.as_deref(),
            Some(file.as_path()),
            "the original's path"
        );
        assert!(b.has_unsaved_changes(), "recovered is not saved");
        assert!(copy_of(&b).is_file(), "this run has a copy of it at once");
        assert!(!crashed_dir.exists(), "the old folder is gone");
    }

    #[test]
    fn a_run_that_ends_cleanly_leaves_nothing_and_one_that_does_not_leaves_its_folder() {
        let root = tempfile::tempdir().unwrap();
        let clean = Tidemark::start_in(root.path());
        let clean_dir = clean.dir().unwrap().to_path_buf();
        let crashed = Tidemark::start_in(root.path());
        let crashed_dir = crashed.dir().unwrap().to_path_buf();
        assert_ne!(clean_dir, crashed_dir);
        // Another run's folder, held by its lock, is not offered or deleted.
        assert!(crashed.offers.is_empty());
        assert!(is_live(&clean_dir));
        drop(crashed);
        assert!(crashed_dir.exists());
        let mut clean = clean;
        clean.finished = true;
        drop(clean);
        assert!(!clean_dir.exists());
        // The folder with no copy in it that the crash left is cleared at the next start.
        let next = Tidemark::start_in(root.path());
        assert!(next.offers.is_empty());
        assert!(!crashed_dir.exists());
    }

    #[test]
    fn a_copy_older_than_thirty_days_is_deleted_not_offered() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("old");
        std::fs::create_dir_all(&dir).unwrap();
        let meta = Meta {
            name: "Old".into(),
            written: unix_secs(SystemTime::now() - MAX_AGE - Duration::from_secs(60)),
            ..Meta::default()
        };
        std::fs::write(dir.join(META), serde_json::to_vec(&meta).unwrap()).unwrap();
        std::fs::write(dir.join(DOC), b"{}").unwrap();
        assert!(sweep(root.path(), None, SystemTime::now()).is_empty());
        assert!(!dir.exists());
    }

    #[test]
    fn the_cleanup_of_old_media_spares_what_a_copy_names() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("run");
        std::fs::create_dir_all(&dir).unwrap();
        let media = project_io::media_root().join("424242");
        let meta = Meta {
            media: vec![(
                "media/0-a.wav".into(),
                media.join("recordings").join("a.wav"),
            )],
            ..Meta::default()
        };
        std::fs::write(dir.join(META), serde_json::to_vec(&meta).unwrap()).unwrap();
        assert_eq!(protected_media_dirs(root.path()), vec![media]);
    }

    #[test]
    fn the_time_is_written_as_a_date_and_a_clock() {
        assert_eq!(time_text(UNIX_EPOCH), "1970-01-01 00:00 UTC");
        // 2026-11-30 21:26:17 UTC
        let t = UNIX_EPOCH + Duration::from_secs(1_796_073_977);
        assert_eq!(time_text(t), "2026-11-30 21:26 UTC");
    }
}
