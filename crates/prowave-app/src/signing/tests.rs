#![allow(clippy::unwrap_used)]
use super::*;
use crate::ui_test::Harness;
use prowave_project::ProjectDoc;

/// A store in a folder of its own, so that no test touches the user's key.
fn ui_with_store(dir: &Path) -> UiState {
    let mut s = UiState::new();
    s.file_menu.signing.store = Some(Store {
        dir: Some(dir.join("settings")),
    });
    s
}

fn project(dir: &Path) -> PathBuf {
    let path = dir.join("song.prowave");
    prowave_project::save(&path, &ProjectDoc::default(), &[]).unwrap();
    path
}

#[test]
fn a_save_is_signed_when_asked_and_opening_says_by_whom() {
    let dir = tempfile::tempdir().unwrap();
    let path = project(dir.path());
    let mut s = ui_with_store(dir.path());
    let store = s.file_menu.signing.store();

    saved(&mut s, &path);
    assert_eq!(signature::verify(&path).unwrap(), Status::Unsigned);
    assert!(s.status.is_none() && store.identity().unwrap().is_none());

    let prefs = Prefs {
        sign: true,
        name: "Ada".into(),
    };
    store.save_prefs(&prefs).unwrap();
    assert_eq!(store.prefs(), prefs);
    saved(&mut s, &path);
    assert_eq!(s.status.as_deref(), Some("saved and signed"));
    let key = store.identity().unwrap().unwrap().public_key();

    s.status = None;
    opened(&mut s, &path);
    assert_eq!(s.status.as_deref(), Some("signed by Ada (your key)"));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let file = dir.path().join("settings/signing-key");
        let mode = std::fs::metadata(file).unwrap().permissions().mode();
        assert_eq!(mode & 0o077, 0);
    }

    // Another user sees an unknown key until they trust it.
    let mut other = ui_with_store(&dir.path().join("other"));
    opened(&mut other, &path);
    assert!(other.status.take().unwrap().contains("have not trusted"));
    let theirs = other.file_menu.signing.store();
    theirs.trust(key, Some("Ada L.")).unwrap();
    opened(&mut other, &path);
    assert_eq!(
        other.status.as_deref(),
        Some("signed by Ada (a key you trust)")
    );
    theirs.trust(key, None).unwrap();
    assert!(theirs.trusted().is_empty());

    // Saving without signing says that the signature is gone.
    store.save_prefs(&Prefs::default()).unwrap();
    prowave_project::save(&path, &ProjectDoc::default(), &[]).unwrap();
    saved(&mut s, &path);
    assert!(s.status.as_deref().unwrap().contains("without a signature"));
}

#[test]
fn a_file_that_does_not_match_its_signature_opens_the_window() {
    let dir = tempfile::tempdir().unwrap();
    let path = project(dir.path());
    let mut s = ui_with_store(dir.path());
    let store = s.file_menu.signing.store();
    store.sign(&path, "Ada").unwrap();
    // Change one letter of the signed name.
    let mut bytes = std::fs::read(&path).unwrap();
    let at = bytes.windows(3).rposition(|w| w == b"Ada").unwrap();
    bytes[at] = b'E';
    std::fs::write(&path, bytes).unwrap();
    opened(&mut s, &path);
    assert!(s.file_menu.signing.is_open());
    assert!(s.status.as_deref().unwrap().contains("does not match"));
}

#[test]
fn the_window_draws_every_state_of_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = project(dir.path());
    let mut s = ui_with_store(dir.path());
    let mut p = Project::empty();
    crate::menus::apply("Project Signature…", &mut p, &mut s);
    assert!(s.file_menu.signing.is_open());
    let mut h = Harness::new(900.0, 700.0);
    // Never saved, unsigned, signed, and broken.
    h.settle(|ui| show(&ui.ctx().clone(), &mut p, &mut s));
    saved(&mut s, &path);
    h.settle(|ui| show(&ui.ctx().clone(), &mut p, &mut s));
    let store = s.file_menu.signing.store();
    store.sign(&path, "Ada").unwrap();
    crate::menus::apply("Project Signature…", &mut p, &mut s);
    h.settle(|ui| show(&ui.ctx().clone(), &mut p, &mut s));
    s.file_menu.signing.project = Some((path, Status::Broken(Fault::Changed("x".into()))));
    h.settle(|ui| show(&ui.ctx().clone(), &mut p, &mut s));
    assert!(s.file_menu.signing.is_open());
}

#[test]
fn a_damaged_key_is_not_replaced() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store {
        dir: Some(dir.path().into()),
    };
    store.write("signing-key", "not a key").unwrap();
    assert!(store.identity_or_new().is_err());
    assert_eq!(store.read("signing-key").as_deref(), Some("not a key"));
}
