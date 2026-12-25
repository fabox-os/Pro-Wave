use super::*;
use crate::model::TrackKind;
use crate::track_dialogs::TRACK_COLORS;
use crate::waker::Waker;
use crate::ViewState;

fn rig() -> (Project, ViewState) {
    let mut p = Project::empty();
    p.tracks.clear();
    p.add_track(TrackKind::Instrument);
    p.add_track(TrackKind::Instrument);
    p.add_empty_region(0, 1.0).unwrap();
    p.add_empty_region(0, 3.0).unwrap();
    p.add_empty_region(1, 1.0).unwrap();
    (p, ViewState::new())
}

#[test]
fn a_colour_goes_to_the_selected_regions_or_else_to_the_selected_track() {
    let (mut p, mut s) = rig();
    let red = TRACK_COLORS[4];
    s.tracks.select_many(&[(0, 0), (1, 0)]);
    assert!(give_color(&mut p, &s, red));
    assert_eq!(p.tracks[0].regions[0].params.color, Some(red));
    assert_eq!(p.tracks[1].regions[0].params.color, Some(red));
    assert_eq!(p.tracks[0].regions[1].params.color, None, "not selected");
    assert_ne!(p.tracks[0].color, red, "the tracks keep their colour");
    assert!(!give_color(&mut p, &s, red), "nothing changed");
    // No region selected: the selected track takes it.
    s.tracks.clear_selection();
    p.selected_track = 1;
    let blue = TRACK_COLORS[1];
    assert!(give_color(&mut p, &s, blue));
    assert_eq!(p.tracks[1].color, blue);
    assert_eq!(current(&p, &s), Some(blue));
}

#[test]
fn a_region_keeps_its_own_colour_when_its_track_changes_and_by_track_takes_it_away() {
    let (mut p, mut s) = rig();
    let green = TRACK_COLORS[0];
    s.tracks.select_only(0, 0);
    give_color(&mut p, &s, green);
    assert_eq!(current(&p, &s), Some(green));
    p.tracks[0].color = TRACK_COLORS[5];
    assert_eq!(current(&p, &s), Some(green), "its own colour");
    assert!(can_reset(&p, &s));
    color_by_track(&mut p, &s);
    assert_eq!(p.tracks[0].regions[0].params.color, None);
    assert_eq!(current(&p, &s), Some(TRACK_COLORS[5]), "the track's again");
    assert!(!can_reset(&p, &s));
}

#[test]
fn the_region_colour_is_saved_in_the_project_file_and_odd_files_still_open() {
    let (mut p, _) = rig();
    let purple = TRACK_COLORS[3];
    p.tracks[0].regions[1].params.color = Some(purple);
    let (doc, _) = crate::project_io::to_doc(&p);
    assert_eq!(doc.tracks[0].regions[1].color, Some(purple.to_array()));
    assert_eq!(doc.tracks[0].regions[0].color, None);
    let dir = tempfile::tempdir().unwrap();
    let (q, _) = crate::project_io::from_doc(&doc, dir.path(), &Waker::default());
    assert_eq!(q.tracks[0].regions[1].params.color, Some(purple));
    assert_eq!(q.tracks[0].regions[0].params.color, None);
}
