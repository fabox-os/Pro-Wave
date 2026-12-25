use super::{length_text, marker_length, position_text};
use crate::model::Project;

fn project() -> Project {
    let mut p = Project::empty();
    p.tracks.clear();
    p.markers.clear();
    p.add_marker(0.0);
    p.add_marker(8.0);
    p.add_marker(16.0);
    p
}

#[test]
fn a_marker_runs_to_the_next_and_the_last_to_the_end_of_the_song() {
    let mut p = project();
    assert_eq!(marker_length(&p, 0), 8.0);
    assert_eq!(marker_length(&p, 1), 8.0);
    // No region yet: the last marker has no length.
    assert_eq!(marker_length(&p, 2), 0.0);
    p.add_track(crate::model::TrackKind::Instrument);
    let ri = p.add_empty_region(0, 6.0).unwrap();
    p.tracks[0].regions[ri].len_bars = 4.0;
    let end = p.region_end_beats(&p.tracks[0].regions[ri]);
    assert!(end > 16.0);
    assert_eq!(marker_length(&p, 2), end - 16.0);
}

#[test]
fn positions_and_lengths_read_as_bar_beat_division_tick() {
    let p = project();
    assert_eq!(position_text(&p, 0.0), "1 1 1 1");
    assert_eq!(position_text(&p, 8.0), "3 1 1 1");
    assert_eq!(length_text(&p, 8.0, 0.0), "2 0 0 0");
    assert_eq!(length_text(&p, 1.25, 0.0), "0 1 1 0");
}
