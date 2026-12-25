use super::*;
use crate::waker::Waker;
use crate::ViewState;

fn name_it(s: &mut ViewState, new_name: &str) {
    match s.file_menu.alternatives.ask.as_mut() {
        Some(Ask::New { name, .. } | Ask::Rename { name, .. }) => *name = new_name.into(),
        _ => panic!("no name is asked for"),
    }
}

#[test]
fn the_menu_entries_make_rename_and_delete_an_alternative() {
    let (mut p, mut s) = (Project::demo(), ViewState::new());
    assert!(!crate::menus::enabled("Delete Alternative", &p, &s));
    assert!(!crate::menus::enabled("Rename Alternative…", &p, &s));

    crate::menus::apply("New Alternative…", &mut p, &mut s);
    assert!(s.file_menu.alternatives.is_open());
    answer(&mut p, &mut s, Reply::Ok);
    assert_eq!(p.alternatives.names(), ["Main", "Alternative 2"]);
    assert_eq!(p.alternatives.current(), 1);
    assert_eq!(s.undo_cmd, Some(UndoCmd::Clear));

    crate::menus::apply("Rename Alternative…", &mut p, &mut s);
    name_it(&mut s, "Main");
    answer(&mut p, &mut s, Reply::Ok);
    assert!(s.file_menu.alternatives.is_open(), "the name is taken");
    name_it(&mut s, "Radio edit");
    answer(&mut p, &mut s, Reply::Ok);
    assert_eq!(p.alternatives.names(), ["Main", "Radio edit"]);

    crate::menus::apply("Delete Alternative", &mut p, &mut s);
    answer(&mut p, &mut s, Reply::Cancel);
    assert_eq!(p.alternatives.len(), 2, "cancelled");
    crate::menus::apply("Delete Alternative", &mut p, &mut s);
    answer(&mut p, &mut s, Reply::Ok);
    assert_eq!(p.alternatives.len(), 1);
}

#[test]
fn alternatives_are_saved_in_the_project_file_with_their_audio() {
    let dir = tempfile::tempdir().unwrap();
    let wav = dir.path().join("take.wav");
    prowave_document::test_support::write_wav(&wav);
    let waker = Waker::default();
    let mut p = Project::demo();
    p.tempo = 100.0;
    assert!(alternatives::create(&mut p, "With audio"));
    p.tempo = 80.0;
    let t = p.add_track(crate::model::TrackKind::Audio);
    let audio = crate::import::audio_region(prowave_engine::AudioFile::open(&wav).unwrap(), &waker);
    p.tracks[t]
        .regions
        .push(crate::model::Region::from_audio("take", 1.0, 1.0, audio));
    // The main one is the one on screen when saving: the audio is only in the other.
    assert!(alternatives::switch(&mut p, 0));
    let saved = crate::project_io::save_project(&p, &dir.path().join("Song")).unwrap();
    std::fs::remove_file(&wav).unwrap();

    let (mut back, warnings) = crate::project_io::open_project(&saved, &waker).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(back.alternatives.names(), ["Main", "With audio"]);
    assert_eq!((back.alternatives.current(), back.tempo), (0, 100.0));
    assert!(alternatives::switch(&mut back, 1));
    assert_eq!(back.tempo, 80.0);
    let audio = back.tracks.last().unwrap().regions[0]
        .audio
        .as_ref()
        .unwrap();
    assert!(audio.file.path.is_file(), "from inside the project");
    // Saving what was just opened changes nothing.
    assert!(alternatives::switch(&mut back, 0));
    let (first, _) = crate::project_io::open_project(&saved, &waker).unwrap();
    assert_eq!(
        crate::file_commands::content(&back).alternatives.len(),
        crate::file_commands::content(&first).alternatives.len()
    );
}
