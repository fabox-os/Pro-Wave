//! The File commands through GPUI's test context, against a real session and real files: save
//! and open through the file dialogs, the "save changes?" question, closing the window, the
//! recovery offer, and files dropped on the window. The dialogs answer from a script.

mod support;

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use gpui::{Entity, ExternalPaths, FileDropEvent, Task, TestAppContext, VisualTestContext};
use prowave_document::model::Project;
use prowave_document::project_io;
use prowave_document::waker::Waker;
use prowave_gpui::shell::{PickFile, Shell};
use prowave_studio::launch::Launch;
use prowave_studio::session::Session;
use prowave_studio::tidemark::Tidemark;
use support::*;

/// A folder of the test's own, removed when the test ends.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let path =
            std::env::temp_dir().join(format!("prowave-gpui-test-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&path).expect("a folder");
        Self(path)
    }

    fn path(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// What the file dialogs were asked, and what they answer next.
#[derive(Default)]
struct Dialogs {
    asked: Vec<String>,
    answers: Vec<Option<PathBuf>>,
}

fn script(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Rc<RefCell<Dialogs>> {
    let dialogs = Rc::new(RefCell::new(Dialogs::default()));
    let seen = dialogs.clone();
    let pick: PickFile = Rc::new(move |spec, _, _| {
        let mut dialogs = seen.borrow_mut();
        dialogs
            .asked
            .push(format!("{:?} {:?}", spec.picker, spec.file_name));
        let answer = if dialogs.answers.is_empty() {
            None
        } else {
            dialogs.answers.remove(0)
        };
        Task::ready(answer)
    });
    shell.update(cx, |shell, _| shell.set_file_dialogs(pick));
    dialogs
}

fn pick(shell: &Entity<Shell>, cx: &mut VisualTestContext, id: &str) {
    shell.update_in(cx, |shell, window, cx| shell.pick(id, window, cx));
    cx.run_until_parked();
}

fn mute(s: &Session) -> bool {
    s.project.tracks[0].mute
}

fn saved_mute(path: &Path) -> bool {
    let waker = Waker::new(|_| {});
    let (project, _) = project_io::open_project(path, &waker).expect("a project file");
    project.tracks[0].mute
}

fn unsaved(s: &Session) -> bool {
    s.has_unsaved_changes()
}

/// A session that asks before unsaved changes are lost, as the program's does.
fn guarded(folder: &Folder) -> Session {
    let mut session = prowave_gpui::scenes::session();
    session.tidemark = Tidemark::start_in(&folder.path("recovery"));
    session
}

#[gpui::test]
fn a_project_is_saved_and_opened_again(cx: &mut TestAppContext) {
    let folder = Folder::new("save");
    let song = folder.path("song.prowave");
    let (shell, cx) = open(cx);
    let dialogs = script(&shell, cx);
    click(cx, "mixer-t0-M");
    assert!(read(&shell, cx, unsaved));

    // Save on a project with no file asks for one; cancelled, nothing is written.
    key(cx, SAVE);
    assert_eq!(dialogs.borrow().asked.len(), 1);
    assert!(read(&shell, cx, unsaved));
    assert!(!drawn(cx, "file-dialog-cover"), "the dialog is gone");

    dialogs.borrow_mut().answers.push(Some(song.clone()));
    key(cx, SAVE);
    assert!(song.exists(), "{}", status(&shell, cx));
    assert!(!read(&shell, cx, unsaved));
    assert!(saved_mute(&song));
    assert_eq!(read(&shell, cx, |s| s.project.name.clone()), "song");

    // Saved again to the same file, with no question.
    click(cx, "mixer-t0-M");
    key(cx, SAVE);
    assert_eq!(dialogs.borrow().asked.len(), 2);
    assert!(!saved_mute(&song));

    // File > New empties the window; File > Open brings the song back.
    pick(&shell, cx, "New…");
    assert_eq!(read(&shell, cx, |s| s.path.clone()), None);
    assert!(drawn(cx, "mixer-t0-fader"));
    dialogs.borrow_mut().answers.push(Some(song.clone()));
    pick(&shell, cx, "Open…");
    assert_eq!(read(&shell, cx, |s| s.path.clone()), Some(song.clone()));
    assert_eq!(
        read(&shell, cx, |s| s.project.tracks[0].name.clone()),
        "Audio 1"
    );
}

#[gpui::test]
fn discarding_commands_ask_first(cx: &mut TestAppContext) {
    let folder = Folder::new("ask");
    let song = folder.path("song.prowave");
    let (shell, cx) = open(cx);
    let dialogs = script(&shell, cx);
    click(cx, "mixer-t0-M");

    pick(&shell, cx, "New…");
    assert!(drawn(cx, "prompt"));
    // Nothing behind the question works: not the pointer, not the keys.
    click(cx, "mixer-t0-S");
    key(cx, "space");
    assert!(!read(&shell, cx, |s| s.project.tracks[0].solo
        || s.project.playing));
    click(cx, "prompt-cancel");
    assert!(!drawn(cx, "prompt"));
    assert!(read(&shell, cx, mute));

    // Escape is Cancel.
    pick(&shell, cx, "New…");
    key(cx, "escape");
    assert!(!drawn(cx, "prompt"));
    assert!(read(&shell, cx, mute));

    // Save, with a file chosen: saved, and then the command runs.
    dialogs.borrow_mut().answers.push(Some(song.clone()));
    pick(&shell, cx, "New…");
    click(cx, "prompt-save");
    cx.run_until_parked();
    assert!(saved_mute(&song));
    assert!(!read(&shell, cx, mute));

    // Don't Save drops the changes.
    click(cx, "mixer-t0-S");
    pick(&shell, cx, "New…");
    click(cx, "prompt-dont-save");
    assert!(!read(&shell, cx, |s| s.project.tracks[0].solo));

    // Revert asks too, and reads the file again.
    dialogs.borrow_mut().answers.push(Some(song.clone()));
    pick(&shell, cx, "Open…");
    click(cx, "mixer-t0-M");
    assert!(!read(&shell, cx, mute));
    pick(&shell, cx, "Revert to Saved");
    click(cx, "prompt-revert");
    assert!(read(&shell, cx, mute));
}

#[gpui::test]
fn closing_with_unsaved_changes_asks(cx: &mut TestAppContext) {
    let folder = Folder::new("close");
    let (shell, cx) = open_session(cx, guarded(&folder), true);
    click(cx, "mixer-t0-M");
    assert!(!cx.simulate_close(), "not yet");
    cx.run_until_parked();
    assert!(drawn(cx, "prompt"));
    click(cx, "prompt-cancel");
    assert!(!drawn(cx, "prompt"));
    assert_eq!(cx.update(|_, cx| cx.windows().len()), 1);

    assert!(!cx.simulate_close());
    cx.run_until_parked();
    let at = center(cx, "prompt-dont-save");
    cx.simulate_click(at, gpui::Modifiers::none());
    cx.run_until_parked();
    assert_eq!(cx.cx.update(|cx| cx.windows().len()), 0, "closed");
    drop(shell);
}

#[gpui::test]
fn closing_with_nothing_to_save_closes(cx: &mut TestAppContext) {
    let folder = Folder::new("clean");
    let (_shell, cx) = open_session(cx, guarded(&folder), true);
    assert!(cx.simulate_close());
}

#[gpui::test]
fn saving_from_the_question_on_close_writes_and_closes(cx: &mut TestAppContext) {
    let folder = Folder::new("close-save");
    let song = folder.path("song.prowave");
    let (shell, cx) = open_session(cx, guarded(&folder), true);
    let dialogs = script(&shell, cx);
    dialogs.borrow_mut().answers.push(Some(song.clone()));
    click(cx, "mixer-t0-M");
    assert!(!cx.simulate_close());
    cx.run_until_parked();
    let at = center(cx, "prompt-save");
    cx.simulate_click(at, gpui::Modifiers::none());
    cx.run_until_parked();
    assert!(saved_mute(&song));
    assert_eq!(cx.cx.update(|cx| cx.windows().len()), 0, "closed");
    drop(shell);
}

#[gpui::test]
fn work_an_earlier_run_left_is_offered_and_recovered(cx: &mut TestAppContext) {
    let folder = Folder::new("recover");
    // An earlier run that ended without a word: its copy stays behind.
    let mut lost = guarded(&folder);
    lost.project.tracks[0].name = "Lost take".into();
    lost.write_recovery_copy_now(&Waker::new(|_| {}));
    drop(lost);

    let session = guarded(&folder);
    assert_eq!(session.tidemark.offers.len(), 1, "a copy is offered");
    let (shell, cx) = open_session(cx, session, true);
    assert!(drawn(cx, "prompt"));
    click(cx, "prompt-recover");
    assert!(!drawn(cx, "prompt"));
    let name = read(&shell, cx, |s| s.project.tracks[0].name.clone());
    assert_eq!(name, "Lost take");
}

#[gpui::test]
fn files_dropped_on_the_window_go_into_the_project(cx: &mut TestAppContext) {
    let folder = Folder::new("drop");
    let wav = folder.path("loop.wav");
    write_wav(&wav);
    let (shell, cx) = open(cx);
    // Reading the file starts a thread that wakes the session from outside the test's own.
    cx.executor().allow_parking();
    let at = center(cx, "track-header-0");
    let paths = ExternalPaths(vec![wav.clone()].into());
    cx.simulate_event(FileDropEvent::Entered {
        position: at,
        paths,
    });
    cx.run_until_parked();
    cx.simulate_event(FileDropEvent::Pending { position: at });
    cx.run_until_parked();
    cx.simulate_event(FileDropEvent::Submit { position: at });
    cx.run_until_parked();
    let tracks = read(&shell, cx, |s| {
        let names = s.project.tracks.iter().map(|t| t.name.clone());
        (names.collect::<Vec<_>>(), s.ui.status.clone())
    });
    assert_eq!(tracks.0.len(), 2, "{tracks:?}");
    let regions = read(&shell, cx, |s| s.project.tracks[1].regions.len());
    assert_eq!(regions, 1, "the file is a region of its new track");
}

/// A tenth of a second of silence.
fn write_wav(path: &Path) {
    let samples = 4_800_u32;
    let data = samples * 2;
    let mut bytes = Vec::new();
    bytes.extend_from_slice(b"RIFF");
    bytes.extend_from_slice(&(36 + data).to_le_bytes());
    bytes.extend_from_slice(b"WAVEfmt ");
    bytes.extend_from_slice(&16_u32.to_le_bytes());
    bytes.extend_from_slice(&1_u16.to_le_bytes());
    bytes.extend_from_slice(&1_u16.to_le_bytes());
    bytes.extend_from_slice(&48_000_u32.to_le_bytes());
    bytes.extend_from_slice(&96_000_u32.to_le_bytes());
    bytes.extend_from_slice(&2_u16.to_le_bytes());
    bytes.extend_from_slice(&16_u16.to_le_bytes());
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&data.to_le_bytes());
    bytes.resize(bytes.len() + data as usize, 0);
    std::fs::write(path, bytes).expect("a wav file");
}

#[gpui::test]
fn the_command_line_opens_a_project_and_plays_it(cx: &mut TestAppContext) {
    let folder = Folder::new("launch");
    let song = folder.path("song.prowave");
    let mut project = Project::empty();
    project.tracks[0].name = "From the command line".into();
    project_io::save_project(&project, &song).expect("saved");
    let launch = Launch::parse([song.clone().into_os_string(), "--play".into()]);

    let (shell, cx) = open(cx);
    change(&shell, cx, |s| s.launch(&launch, &Waker::new(|_| {})));
    assert_eq!(read(&shell, cx, |s| s.path.clone()), Some(song));
    assert!(read(&shell, cx, |s| s.project.playing));
    assert!(drawn(cx, "track-header-0"));
}

#[gpui::test]
fn the_recovery_copy_s_timer_does_not_keep_the_window_busy(cx: &mut TestAppContext) {
    let folder = Folder::new("rest");
    let (shell, cx) = open_session(cx, guarded(&folder), true);
    pass(cx, 2_000);
    shell.read_with(cx, |shell, _| {
        assert!(shell.tick_pending(), "the next copy is waited for");
        assert!(!shell.settling());
        assert!(!shell.moving());
    });
}
