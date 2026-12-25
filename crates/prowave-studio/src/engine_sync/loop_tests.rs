use crate::model::{Note, Project, TrackKind};
use crate::waker::Waker;

fn rig(bars: f32) -> Project {
    let mut p = Project::empty();
    p.tracks.clear();
    p.add_track(TrackKind::Instrument);
    let ri = p.add_empty_region(0, 1.0).unwrap();
    let r = &mut p.tracks[0].regions[ri];
    r.len_bars = bars;
    r.notes.push(Note {
        start: 0.0,
        len: 0.5,
        pitch: 36,
        vel: 100,
        ..Default::default()
    });
    p
}

fn starts(p: &Project) -> Vec<f64> {
    let mut s: Vec<f64> = crate::engine_sync::song_notes_for_test(p)
        .iter()
        .map(|n| n.start_beat)
        .collect();
    s.sort_by(f64::total_cmp);
    s
}

#[test]
fn a_region_without_a_loop_has_no_repeats_and_its_loop_ends_where_it_does() {
    let p = rig(1.0);
    let r = &p.tracks[0].regions[0];
    assert!(p.loop_repeats(r).is_empty());
    assert_eq!(p.region_loop_end_beats(r), p.region_end_beats(r));
    assert_eq!(starts(&p), vec![0.0]);
}

#[test]
fn a_loop_repeats_the_region_whole_and_then_cut_short() {
    let mut p = rig(1.0);
    // One bar is 4 beats: a loop of 10 beats is two whole repeats and half of a third.
    p.tracks[0].regions[0].params.loop_beats = 10.0;
    let r = &p.tracks[0].regions[0];
    assert_eq!(p.loop_repeats(r), vec![(4.0, 4.0), (8.0, 4.0), (12.0, 2.0)]);
    assert_eq!(p.region_loop_end_beats(r), 14.0);
    assert_eq!(starts(&p), vec![0.0, 4.0, 8.0, 12.0]);
}

#[test]
fn the_last_repeat_drops_the_notes_that_start_after_the_loop_ends() {
    let mut p = rig(1.0);
    p.tracks[0].regions[0].notes.push(Note {
        start: 3.0,
        len: 0.5,
        pitch: 38,
        vel: 100,
        ..Default::default()
    });
    // The loop ends 1 beat into the first repeat: its note at 0 plays, its note at 3 does not.
    p.tracks[0].regions[0].params.loop_beats = 1.0;
    assert_eq!(starts(&p), vec![0.0, 3.0, 4.0]);
}

#[test]
fn a_muted_region_does_not_loop_and_the_loop_is_saved_in_the_project_file() {
    let mut p = rig(1.0);
    p.tracks[0].regions[0].params.loop_beats = 8.0;
    let (doc, _) = crate::project_io::to_doc(&p);
    assert_eq!(doc.tracks[0].regions[0].loop_beats, 8.0);
    let dir = tempfile::tempdir().unwrap();
    let (q, _) = crate::project_io::from_doc(&doc, dir.path(), &Waker::default());
    assert_eq!(q.tracks[0].regions[0].params.loop_beats, 8.0);
    // A wild saved value is put right.
    let mut odd = doc.clone();
    odd.tracks[0].regions[0].loop_beats = f32::NAN;
    let (r, _) = crate::project_io::from_doc(&odd, dir.path(), &Waker::default());
    assert_eq!(r.tracks[0].regions[0].params.loop_beats, 0.0);
    p.tracks[0].regions[0].params.mute = true;
    assert!(starts(&p).is_empty());
}
