use super::*;
use crate::pattern::drums;
use crate::pattern::PatternParams;
use crate::piano_roll::Area;

use crate::step_editor::{drum_name, row_name};
use edit::{next_row_pitch, velocity_at};

#[test]
fn rows_are_named_after_drums_or_notes() {
    assert_eq!(note_name(60), "C3");
    assert_eq!(note_name(61), "C#3");
    assert_eq!(note_name(0), "C-2");
    assert_eq!(row_name(36, true), "Kick");
    assert_eq!(row_name(36, false), "C1");
    assert_eq!(row_name(37, true), "C#1", "no drum there: its note");
    // Every pitch the Drummer plays has a name.
    for pitch in [
        36, 38, 39, 40, 41, 42, 43, 44, 45, 46, 47, 48, 49, 50, 51, 54, 56,
    ] {
        assert!(drum_name(pitch).is_some(), "{pitch}");
    }
}

#[test]
fn a_new_row_takes_the_next_drum_or_a_lower_pitch() {
    let mut p = PatternParams::drums();
    // The drum pattern already has a kick, snare, clap, hats, tom and crash.
    assert_eq!(next_row_pitch(&p, true), drums::RIDE);
    assert_eq!(next_row_pitch(&p, false), 34);
    p.rows.clear();
    assert_eq!(next_row_pitch(&p, true), drums::KICK);
    assert_eq!(next_row_pitch(&p, false), 60);
    let m = PatternParams::melodic();
    assert_eq!(next_row_pitch(&m, false), 53);
}

#[test]
fn the_height_of_a_click_is_its_velocity() {
    let cell = Area::new(0.0, 100.0, 30.0, 24.0);
    assert_eq!(velocity_at(100.0, cell), 127);
    assert_eq!(
        velocity_at(124.0, cell),
        16,
        "the bottom is soft, not silent"
    );
    assert!(velocity_at(112.0, cell) > 55 && velocity_at(112.0, cell) < 75);
    assert_eq!(velocity_at(0.0, cell), 127);
}

#[test]
fn drum_tracks_are_the_drummer_and_kit_instruments() {
    let drummer = Track::new("D", TrackKind::Drummer);
    assert!(is_drum_track(&drummer));
    let mut synth = Track::new("S", TrackKind::Instrument);
    assert!(!is_drum_track(&synth));
    synth.instrument = Some("Drum Machine");
    assert!(is_drum_track(&synth));
}

#[test]
fn a_drum_machine_track_is_a_drum_track_and_its_rows_are_named_after_its_pads() {
    use crate::drum_kit::DrumsUse;
    let mut t = Track::new("Beats", TrackKind::Instrument);
    assert!(!is_drum_track(&t));
    t.drums = Some(DrumsUse::new());
    assert!(is_drum_track(&t));
    let mut kit = DrumsUse::new();
    assert_eq!(row_label(36, true, Some(&kit)), "Kick");
    assert_eq!(row_label(46, true, Some(&kit)), "Open Hi-Hat");
    kit.pads[1].set_sound(1, std::path::Path::new("/kits/snap.wav"));
    assert_eq!(row_label(37, true, Some(&kit)), "snap.wav");
    // Outside the pads it falls back to the General MIDI name, then the note.
    assert_eq!(row_label(84, true, Some(&kit)), "C5");
    assert_eq!(row_label(36, true, None), "Kick");
}
