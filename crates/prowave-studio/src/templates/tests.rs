use super::*;
use crate::waker::Waker;
use crate::ViewState;

#[test]
fn a_template_is_saved_listed_and_opens_with_the_same_tracks() {
    let dir = tempfile::tempdir().unwrap();
    let (mut p, mut s) = (Project::demo(), ViewState::new());
    s.file_menu.template.dir = Some(dir.path().to_path_buf());
    crate::menus::apply("Save as Template…", &mut p, &mut s);
    assert!(s.file_menu.template.is_open());
    s.file_menu.template.window.as_mut().unwrap().name = "Band v1.2".into();
    p.tempo = 97.0;
    answer(&p, &mut s, Reply::Ok);
    assert!(!s.file_menu.template.is_open());

    let found = list_in(dir.path());
    assert_eq!(found, [dir.path().join("Band v1.2.prowave")]);
    let waker = Waker::default();
    let (opened, warnings) = crate::project_io::open_project(&found[0], &waker).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(opened.tracks.len(), p.tracks.len());
    assert_eq!(opened.tempo, 97.0);
}

#[test]
fn an_existing_template_is_only_replaced_when_confirmed() {
    let dir = tempfile::tempdir().unwrap();
    let (mut p, mut s) = (Project::demo(), ViewState::new());
    s.file_menu.template.dir = Some(dir.path().to_path_buf());
    p.tempo = 100.0;
    save(&p, dir.path(), "Mine").unwrap();
    p.tempo = 140.0;
    open(&mut p, &mut s);
    s.file_menu.template.window.as_mut().unwrap().name = "Mine".into();
    answer(&p, &mut s, Reply::Ok);
    let waker = Waker::default();
    let tempo = || {
        crate::project_io::open_project(&dir.path().join("Mine.prowave"), &waker)
            .unwrap()
            .0
            .tempo
    };
    assert!(s.file_menu.template.is_open(), "asks first");
    assert_eq!(tempo(), 100.0);
    answer(&p, &mut s, Reply::Cancel);
    assert!(s.file_menu.template.is_open(), "back to the name");
    answer(&p, &mut s, Reply::Ok);
    answer(&p, &mut s, Reply::Ok);
    assert!(!s.file_menu.template.is_open());
    assert_eq!(tempo(), 140.0);
}

#[test]
fn a_name_that_would_leave_the_folder_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let (mut p, mut s) = (Project::demo(), ViewState::new());
    s.file_menu.template.dir = Some(dir.path().join("t"));
    open(&mut p, &mut s);
    s.file_menu.template.window.as_mut().unwrap().name = "../escape".into();
    answer(&p, &mut s, Reply::Ok);
    assert!(s.file_menu.template.is_open());
    assert!(!dir.path().join("escape.prowave").exists());
}
