use super::*;
use crate::library::actions::{deletable, delete, load_hit, save_as};
use crate::model::TrackKind;
use crate::waker::Waker;
use crate::ViewState;

fn state(dir: &std::path::Path) -> ViewState {
    let mut s = ViewState::new();
    s.library.patch_dir = Some(dir.join("patches"));
    s.library.sound_dir = Some(dir.join("sounds"));
    s
}

#[test]
fn every_category_except_user_patches_has_patches() {
    for c in CATEGORIES.iter().skip(1) {
        assert!(!c.patches.is_empty(), "{}", c.name);
    }
    assert!(CATEGORIES[USER].patches.is_empty());
}

#[test]
fn a_strip_saved_as_a_patch_is_listed_searched_loaded_and_deleted() {
    let dir = tempfile::tempdir().expect("dir");
    let mut p = Project::demo();
    let ti = p.add_track(TrackKind::Instrument);
    p.selected_track = ti;
    p.tracks[ti].volume_db = -7.0;
    let mut s = state(dir.path());
    assert!(save_as(&p, &mut s, "Night Keys"));
    assert_eq!(s.library.user_patches().len(), 1);
    let hits = s.library.search_hits("night");
    assert!(hits.contains(&Hit::User(0)));
    assert!(s.library.search_hits("zzzz").is_empty());

    p.tracks[ti].volume_db = 0.0;
    p.tracks[ti].name = "Other".into();
    load_hit(&mut p, &mut s, &Hit::User(0), &Waker::default());
    assert_eq!(p.tracks[ti].volume_db, -7.0);
    assert_eq!(p.tracks[ti].name, "Night Keys");
    assert!(s.library.is_loaded(&Hit::User(0)));

    let doomed = deletable(&mut s.library).expect("loaded patch");
    delete(&mut s, &doomed);
    assert!(s.library.user_patches().is_empty());
    assert!(deletable(&mut s.library).is_none());
}

#[test]
fn a_search_finds_a_whole_category_by_its_name() {
    let mut v = LibraryView {
        patch_dir: Some(std::env::temp_dir().join("prowave-no-such-patches")),
        ..LibraryView::default()
    };
    let clavs = v.search_hits("vintage clav");
    assert_eq!(clavs.len(), 3);
}
