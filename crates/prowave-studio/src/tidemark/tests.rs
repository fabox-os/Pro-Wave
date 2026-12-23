use super::*;
use crate::model::Project;
use crate::session::tests::session;

/// A session whose recovery copies go to a new folder in `root`.
fn session_in(root: &Path) -> Session {
    let mut a = session();
    a.tidemark = Tidemark::start_in(root);
    a
}

fn tick_when_due(a: &mut Session) {
    a.tidemark.next = Instant::now();
    a.write_due_recovery_copy(&Waker::default());
    a.tidemark.wait();
}

fn copy_of(a: &Session) -> PathBuf {
    a.tidemark.dir().unwrap().join(DOC)
}

#[test]
fn a_copy_is_written_only_while_there_are_unsaved_changes() {
    let root = tempfile::tempdir().unwrap();
    let mut a = session_in(root.path());
    let copy = copy_of(&a);

    tick_when_due(&mut a);
    assert!(!copy.exists(), "nothing changed: no copy");

    a.project.tempo = 97.0;
    // Not due yet: two minutes have not passed.
    a.write_due_recovery_copy(&Waker::default());
    a.tidemark.wait();
    assert!(!copy.exists());
    tick_when_due(&mut a);
    assert!(copy.is_file());
    assert!(a.has_unsaved_changes(), "a recovery copy is not a save");
    assert_eq!(a.path, None);

    // The change is taken back: nothing to recover, the copy goes.
    a.project.tempo = Project::demo().tempo;
    tick_when_due(&mut a);
    assert!(!copy.exists());
}

#[test]
fn the_copy_never_touches_the_projects_own_file_and_goes_when_it_is_saved() {
    let root = tempfile::tempdir().unwrap();
    let projects = tempfile::tempdir().unwrap();
    let mut a = session_in(root.path());
    assert!(a.save_to(&projects.path().join("Song")));
    let file = projects.path().join("Song.prowave");
    let before = std::fs::read(&file).unwrap();

    a.project.tempo = 61.0;
    tick_when_due(&mut a);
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
    let mut a = session_in(root.path());
    a.project.tempo = 97.0;
    a.tidemark.offers.push(Candidate {
        dir: root.path().join("gone"),
        name: "Other".into(),
        original: None,
        written: SystemTime::now(),
        meta: Meta::default(),
    });
    tick_when_due(&mut a);
    assert!(!copy_of(&a).exists());
    assert!(a.tidemark.next < Instant::now() + RETRY + Duration::from_secs(1));
}

#[test]
fn a_crashed_runs_copy_is_recovered_as_an_unsaved_project_of_the_original_file() {
    let root = tempfile::tempdir().unwrap();
    let projects = tempfile::tempdir().unwrap();
    let mut a = session_in(root.path());
    assert!(a.save_to(&projects.path().join("Song")));
    let file = projects.path().join("Song.prowave");
    a.project.tempo = 61.0;
    tick_when_due(&mut a);
    let crashed_dir = a.tidemark.dir().unwrap().to_path_buf();
    // The crash: the process ends without a clean exit (`finished` stays false), and
    // the system lets go of the lock.
    drop(a);
    assert!(crashed_dir.join(DOC).is_file(), "the copy is left behind");

    let mut b = session_in(root.path());
    assert_eq!(b.tidemark.offers.len(), 1, "the copy is offered");
    let offer = b.tidemark.offers[0].clone();
    assert_eq!(offer.name, "Song");

    b.recover(&offer, &Waker::default());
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
