use super::*;
use crate::model::TrackKind;
use crate::ui_test::Harness;
use crate::waker::Waker;

fn state(dir: &std::path::Path) -> UiState {
    let mut s = UiState::new();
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

#[test]
fn clicking_a_patch_in_the_window_loads_its_instrument() {
    let dir = tempfile::tempdir().expect("dir");
    let mut p = Project::demo();
    let ti = p.add_track(TrackKind::Instrument);
    p.selected_track = ti;
    let mut s = state(dir.path());
    s.library.search = "Funky Clav".into();
    let mut h = Harness::new(260.0, 700.0);
    h.settle(|ui| show(ui, &mut p, &mut s));
    // The first row of the results column, under the search field.
    let row = egui::pos2(100.0, 195.0);
    h.click(row, |ui| show(ui, &mut p, &mut s));
    assert_eq!(p.tracks[ti].name, "Funky Clav");
    assert_eq!(
        crate::instrument_slot::current(&p.tracks[ti]),
        crate::instrument_slot::Instrument::Plugin(prowave_instruments::Kind::Clav)
    );
    assert_eq!(s.library.loaded_user, None);
}
