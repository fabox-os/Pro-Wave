use super::*;
use crate::prompts::Reply;
use crate::{project_io, rename_project};
use std::path::Path;

fn app() -> Session {
    Session::new(Project::demo(), "0")
}

#[test]
fn save_then_open_tracks_path_name_and_clean_state() {
    let dir = tempfile::tempdir().unwrap();
    let mut a = app();
    a.project.tempo = 97.0;
    assert_ne!(content(&a.project), a.saved);

    assert!(a.save_to(&dir.path().join("Night Drive")));
    let file = dir.path().join("Night Drive.prowave");
    assert_eq!(a.path.as_deref(), Some(file.as_path()));
    assert_eq!(a.project.name, "Night Drive");
    assert_eq!(content(&a.project), a.saved);

    let rev = a.project.song_rev;
    a.project.tempo = 120.0;
    a.open(&file, &Waker::default());
    assert_eq!(a.project.tempo, 97.0);
    assert_ne!(a.project.song_rev, rev, "engine must rebuild the song");
    assert_eq!(content(&a.project), a.saved);
}

#[test]
fn new_with_unsaved_changes_asks_first() {
    let mut clean = app();
    assert!(!clean.ask_before(FileCmd::New), "nothing to lose");
    assert!(clean.ui.ask_save.is_none());

    let mut dirty = app();
    dirty.project.tempo += 1.0;
    assert!(dirty.ask_before(FileCmd::New));
    assert_eq!(dirty.ui.ask_save, Some(FileCmd::New));
}

#[test]
fn save_commands_never_prompt() {
    let dir = tempfile::tempdir().unwrap();
    let mut a = app();
    a.project.tempo += 1.0;
    a.save_to(&dir.path().join("x"));
    a.project.tempo += 1.0;
    assert!(!a.ask_before(FileCmd::Save));
    assert!(a.ui.ask_save.is_none());
    // What the window then does for a project that has a file.
    let file = a.path.clone().unwrap();
    assert!(a.save_to(&file));
    assert_eq!(content(&a.project), a.saved);
}

#[test]
fn open_failure_keeps_the_project_and_reports() {
    let mut a = app();
    let tracks = a.project.tracks.len();
    a.open(Path::new("does-not-exist.prowave"), &Waker::default());
    assert_eq!(a.project.tracks.len(), tracks);
    assert!(a.ui.status.is_some());
}

#[test]
fn saving_and_opening_feed_open_recent_and_a_broken_file_is_forgotten() {
    let dir = tempfile::tempdir().unwrap();
    let mut a = app();
    assert!(a.save_to(&dir.path().join("One")));
    assert!(a.save_to(&dir.path().join("Two")));
    let (one, two) = (
        dir.path().join("One.prowave"),
        dir.path().join("Two.prowave"),
    );
    assert_eq!(a.ui.recent.paths(), [two.clone(), one.clone()]);

    a.open(&one, &Waker::default());
    assert_eq!(a.ui.recent.paths()[0], one);

    let bad = dir.path().join("Bad.prowave");
    std::fs::write(&bad, b"not a zip").unwrap();
    a.ui.recent.add(&bad);
    a.open(&bad, &Waker::default());
    assert!(!a.ui.recent.paths().contains(&bad));
    assert!(a.ui.status.as_deref().unwrap().starts_with("cannot open"));
}

#[test]
fn open_recent_asks_before_discarding_changes() {
    let dir = tempfile::tempdir().unwrap();
    let mut a = app();
    assert!(a.save_to(&dir.path().join("Saved")));
    let file = dir.path().join("Saved.prowave");

    a.project.tempo = 61.0;
    a.ui.recent_pick = Some(file.clone());
    assert!(a.ask_before(FileCmd::OpenRecent));
    assert_eq!(a.ui.ask_save, Some(FileCmd::OpenRecent));
    assert_eq!(a.project.tempo, 61.0, "not replaced until answered");

    // "Don't Save": the pick is still there to open.
    a.ui.ask_save = None;
    let pick = a.ui.recent_pick.take().unwrap();
    a.open(&pick, &Waker::default());
    assert_ne!(a.project.tempo, 61.0);
}

#[test]
fn revert_needs_a_saved_file_and_a_confirmed_change() {
    let dir = tempfile::tempdir().unwrap();
    let mut a = app();
    assert!(a.ask_before(FileCmd::Revert));
    assert!(!a.ui.ask_revert);
    assert!(a.ui.status.as_deref().unwrap().contains("not been saved"));

    assert!(a.save_to(&dir.path().join("Song")));
    assert!(a.ask_before(FileCmd::Revert));
    assert!(!a.ui.ask_revert);
    assert!(a
        .ui
        .status
        .as_deref()
        .unwrap()
        .contains("no unsaved changes"));

    let saved_tempo = a.project.tempo;
    a.project.tempo += 10.0;
    assert!(a.ask_before(FileCmd::Revert));
    assert!(a.ui.ask_revert, "asks before throwing changes away");
    assert_eq!(a.project.tempo, saved_tempo + 10.0);

    // Confirmed: the file is opened again.
    let path = a.path.clone().unwrap();
    a.open(&path, &Waker::default());
    assert_eq!(a.project.tempo, saved_tempo);
    assert_eq!(content(&a.project), a.saved);
}

#[test]
fn save_a_copy_leaves_the_current_project_alone() {
    let dir = tempfile::tempdir().unwrap();
    let mut a = app();
    assert!(a.save_to(&dir.path().join("Original")));
    let (path, name) = (a.path.clone(), a.project.name.clone());
    let recent = a.ui.recent.paths().to_vec();

    a.project.tempo += 5.0;
    assert!(a.save_copy_to(&dir.path().join("Backup")));
    let copy = dir.path().join("Backup.prowave");
    assert!(copy.is_file());
    assert_eq!((a.path.clone(), a.project.name.clone()), (path, name));
    assert_ne!(content(&a.project), a.saved, "still has unsaved changes");
    assert_eq!(a.ui.recent.paths(), recent.as_slice());

    // The copy holds the current state, tempo included.
    let (opened, _) = project_io::open_project(&copy, &Waker::default()).unwrap();
    assert_eq!(opened.tempo, a.project.tempo);
    assert_eq!(opened.name, "Backup");
}

#[test]
fn an_edited_time_signature_is_saved_and_restored() {
    let dir = tempfile::tempdir().unwrap();
    let mut a = app();
    assert!(a
        .project
        .step_signature(crate::model::SigPart::Numerator, 2));
    assert!(a
        .project
        .step_signature(crate::model::SigPart::Denominator, 1));
    assert_eq!(a.project.sig, (6, 8));
    assert_ne!(
        content(&a.project),
        a.saved,
        "a new signature is an unsaved change"
    );

    assert!(a.save_to(&dir.path().join("Waltz")));
    a.project.sig = (4, 4);
    a.open(&dir.path().join("Waltz.prowave"), &Waker::default());
    assert_eq!(a.project.sig, (6, 8));
    assert_eq!(a.project.bar_len(0), 3.0);
}

fn rename(a: &mut Session, name: &str) {
    crate::menus::apply("Rename Project…", &mut a.project, &mut a.ui);
    a.ui.file_menu.rename.window.as_mut().unwrap().name = name.into();
    rename_project::answer(&mut a.ui, Reply::Ok);
    if a.ui.file_cmd.take() == Some(FileCmd::Rename) {
        a.rename_project();
    }
}

#[test]
fn renaming_a_saved_project_renames_its_file() {
    let dir = tempfile::tempdir().unwrap();
    let mut a = app();
    assert!(a.save_to(&dir.path().join("Old")));
    rename(&mut a, "New v2.0");
    let new = dir.path().join("New v2.0.prowave");
    assert!(new.is_file() && !dir.path().join("Old.prowave").exists());
    assert_eq!(a.path.as_deref(), Some(new.as_path()));
    assert_eq!(a.project.name, "New v2.0");
    assert_eq!(content(&a.project), a.saved, "nothing left to save");
}

#[test]
fn renaming_keeps_unsaved_changes_and_never_overwrites() {
    let dir = tempfile::tempdir().unwrap();
    let mut a = app();
    std::fs::write(dir.path().join("Taken.prowave"), b"other").unwrap();
    assert!(a.save_to(&dir.path().join("Mine")));
    a.project.tempo += 1.0;
    rename(&mut a, "Taken");
    assert!(a.ui.file_menu.rename.is_open(), "says why");
    assert_eq!(a.project.name, "Mine");
    assert_eq!(
        std::fs::read(dir.path().join("Taken.prowave")).unwrap(),
        b"other"
    );

    rename(&mut a, "Free");
    assert_eq!(a.project.name, "Free");
    assert_ne!(content(&a.project), a.saved);
}

#[test]
fn an_unsaved_project_only_takes_the_name() {
    let mut a = app();
    rename(&mut a, "Sketch");
    assert_eq!(a.project.name, "Sketch");
    assert_eq!(a.path, None);
}
