use super::*;
use crate::model::{Note, TrackKind};
use crate::tracks_area::{end_move, move_to, DragMode};

fn note(start: f32, len: f32, pitch: u8) -> Note {
    Note {
        start,
        len,
        pitch,
        vel: 90,
        ..Note::default()
    }
}

/// Two instrument tracks and an audio track; the first holds one region at bar 3, two bars
/// long, with a note in each bar.
fn song() -> (Project, TracksView) {
    let mut p = Project::demo();
    p.tracks.truncate(2);
    p.tracks[0].regions.clear();
    p.tracks[1].regions.clear();
    p.add_track(TrackKind::Audio);
    let r = p.add_midi_region(0, 3.0, 2.0).unwrap();
    p.tracks[0].regions[r].notes = vec![note(0.0, 1.0, 60), note(4.0, 1.0, 62)];
    let mut v = TracksView::default();
    v.select_only(0, r);
    (p, v)
}

fn bars(p: &Project, t: usize, r: usize) -> (f32, f32) {
    let r = &p.tracks[t].regions[r];
    (r.start_bar, r.len_bars)
}

#[test]
fn the_right_edge_resizes_and_hides_the_notes_past_it() {
    let (mut p, mut v) = song();
    assert!(resize_begin(&mut p, &mut v, (0, 0), false));
    let start = p.region_start_beats(&p.tracks[0].regions[0]);
    resize_to(&mut p, &v, start + 2.0);
    assert_eq!(bars(&p, 0, 0), (3.0, 0.5));
    assert_eq!(p.tracks[0].regions[0].notes.len(), 2);
    assert!(p.tracks[0].regions[0].params.midi.clip_length);
    // Dragged back past where it was: nothing is hidden, and it is not marked as clipped.
    resize_to(&mut p, &v, start + 12.0);
    assert_eq!(bars(&p, 0, 0), (3.0, 3.0));
    assert!(!p.tracks[0].regions[0].params.midi.clip_length);
    // Never shorter than a sixteenth.
    resize_to(&mut p, &v, start - 10.0);
    assert_eq!(bars(&p, 0, 0), (3.0, 0.0625));
    resize_end(&mut v);
    assert!(v.resize.is_none());
}

#[test]
fn the_left_edge_resizes_and_the_notes_keep_their_time() {
    let (mut p, mut v) = song();
    let start = p.region_start_beats(&p.tracks[0].regions[0]);
    assert!(resize_begin(&mut p, &mut v, (0, 0), true));
    resize_to(&mut p, &v, start + 4.0);
    assert_eq!(bars(&p, 0, 0), (4.0, 1.0));
    let notes = &p.tracks[0].regions[0].notes;
    assert_eq!((notes.len(), notes[0].start, notes[0].pitch), (1, 0.0, 62));
    // Back past the old start, in the same drag: the first note is there again.
    resize_to(&mut p, &v, start - 4.0);
    assert_eq!(bars(&p, 0, 0), (2.0, 3.0));
    let starts: Vec<f32> = p.tracks[0].regions[0]
        .notes
        .iter()
        .map(|n| n.start)
        .collect();
    assert_eq!(starts, [4.0, 8.0]);
}

#[test]
fn a_copy_drag_leaves_the_original_and_a_click_makes_no_copy() {
    let (mut p, mut v) = song();
    let start = p.region_start_beats(&p.tracks[0].regions[0]);
    let copy = copy_begin(&mut p, &mut v, (0, 0), start).unwrap();
    copy_end(&mut p, &mut v, copy);
    assert_eq!(p.tracks[0].regions.len(), 1);
    assert!(v.is_selected(0, 0));

    let copy = copy_begin(&mut p, &mut v, (0, 0), start).unwrap();
    move_to(&mut p, &v, copy, start + 8.0, |b| b);
    copy_end(&mut p, &mut v, copy);
    assert_eq!(p.tracks[0].regions.len(), 2);
    assert_eq!((bars(&p, 0, 0).0, bars(&p, 0, 1).0), (3.0, 5.0));
    assert!(v.is_selected(0, 1) && !v.is_selected(0, 0));
}

#[test]
fn a_region_dragged_down_changes_to_a_track_that_can_hold_it() {
    let (mut p, mut v) = song();
    let start = p.region_start_beats(&p.tracks[0].regions[0]);
    super::super::begin_move(&p, &mut v, (0, 0), start);
    // Two rows down is an audio track: a region of notes stays where it is.
    v.row_offset = 2;
    assert!(!offset_fits(&p, &v.group_drag, 2));
    assert_eq!(end_move(&mut p, &mut v, (0, 0)), (0, 0));
    assert_eq!(p.tracks[0].regions.len(), 1);

    super::super::begin_move(&p, &mut v, (0, 0), start);
    v.row_offset = 1;
    move_to(&mut p, &v, (0, 0), start + 4.0, |b| b);
    let at = end_move(&mut p, &mut v, (0, 0));
    assert_eq!(at, (1, 0));
    assert!(p.tracks[0].regions.is_empty());
    assert_eq!(bars(&p, 1, 0).0, 4.0);
    assert!(v.is_selected(1, 0));
    assert_eq!(p.selected_track, 1);
}

#[test]
fn shuffle_closes_the_gap_on_the_track_a_region_left() {
    let (mut p, mut v) = song();
    p.add_midi_region(0, 5.0, 1.0).unwrap();
    v.drag_mode = DragMode::ShuffleL;
    v.select_only(0, 0);
    let start = p.region_start_beats(&p.tracks[0].regions[0]);
    super::super::begin_move(&p, &mut v, (0, 0), start);
    v.row_offset = 1;
    let at = end_move(&mut p, &mut v, (0, 0));
    assert_eq!(at, (1, 0));
    assert_eq!(bars(&p, 0, 0).0, 3.0);
}

#[test]
fn tracks_inside_a_folded_stack_have_no_row_to_drop_on() {
    let (mut p, _) = song();
    let stack = p.create_track_stack(&[1], false).unwrap();
    assert_eq!(visible_tracks(&p).len(), 4);
    p.tracks[stack].folded = true;
    assert_eq!(visible_tracks(&p), [0, 1, 3]);
    assert_eq!(track_below(&p, 0, 2), Some(3));
    assert_eq!(track_below(&p, 0, -1), None);
}

#[test]
fn a_rubber_band_selects_what_it_touches() {
    let (mut p, mut v) = song();
    p.add_midi_region(1, 7.0, 1.0).unwrap();
    let rows = crate::tracks_area::row_layout(&p, 50.0);
    let beats = (p.bar_to_beats(3.0), p.bar_to_beats(7.0));
    crate::tracks_area::rubber_select(&mut p, &mut v, &rows, beats, (10.0, 90.0), &[]);
    assert_eq!(v.selection(), [(0, 0), (1, 0)]);
    // Only the first row, and with Shift what was selected stays.
    crate::tracks_area::rubber_select(&mut p, &mut v, &rows, beats, (10.0, 20.0), &[(1, 0)]);
    assert_eq!(v.selection(), [(0, 0), (1, 0)]);
    crate::tracks_area::rubber_select(&mut p, &mut v, &rows, (0.0, 1.0), (0.0, 90.0), &[]);
    assert!(v.selection().is_empty());
}
