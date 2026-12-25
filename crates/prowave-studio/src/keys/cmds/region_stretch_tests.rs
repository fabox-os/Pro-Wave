#![allow(clippy::unwrap_used)]
use super::*;
use crate::model::Note;
pub use crate::model::TrackKind;
use crate::waker::Waker;

#[test]
fn notes_and_length_stretch_to_the_locators_and_the_next_region() {
    let mut p = Project::empty();
    let t = p.add_track(TrackKind::Instrument);
    let r = p.add_midi_region(t, 1.0, 1.0).unwrap();
    let note = Note {
        start: 1.0,
        len: 2.0,
        pitch: 60,
        vel: 100,
        ..Note::default()
    };
    p.tracks[t].regions[r].notes.push(note);
    (p.cycle_start, p.cycle_end) = (0.0, 8.0);
    run(&mut p, &[(t, r)], Target::Locators);
    let region = &p.tracks[t].regions[r];
    assert_eq!((region.len_bars, region.notes[0].start), (2.0, 2.0));
    assert_eq!(region.notes[0].len, 4.0);

    let next = p.add_midi_region(t, 4.0, 1.0).unwrap();
    assert!(next != r);
    run(&mut p, &[(t, r)], Target::NextRegion);
    assert_eq!(p.tracks[t].regions[r].len_bars, 3.0);
    assert_eq!(p.tracks[t].regions[r].notes[0].start, 3.0);

    p.tracks[t].regions[r].len_bars = 2.6;
    run(&mut p, &[(t, r)], Target::NearestBar);
    assert_eq!(p.tracks[t].regions[r].len_bars, 3.0);
}

#[test]
fn recorded_audio_is_stretched_with_flex_markers() {
    let path = std::env::temp_dir().join(format!("prowave-stretch-{}.wav", std::process::id()));
    prowave_engine::write_wav(&path, &vec![0.1; 96_000 * 2], 48_000).unwrap();
    let mut p = Project::empty();
    crate::import::import_audio(&mut p, &path, &Waker::default()).unwrap();
    let t = p.tracks.len() - 1;
    let before = p.region_end_beats(&p.tracks[t].regions[0]);
    (p.cycle_start, p.cycle_end) = (0.0, before * 2.0);
    run(&mut p, &[(t, 0)], Target::Locators);
    let audio = p.tracks[t].regions[0].audio.as_ref().unwrap();
    let flex = audio.flex.as_ref().expect("stretched with Flex");
    assert!((flex.length() - 4.0).abs() < 0.01, "{}", flex.length());
    assert!((p.region_end_beats(&p.tracks[t].regions[0]) - before * 2.0).abs() < 0.05);
    // Past four times its length it is left alone.
    (p.cycle_start, p.cycle_end) = (0.0, before * 100.0);
    run(&mut p, &[(t, 0)], Target::Locators);
    let flex = p.tracks[t].regions[0].audio.as_ref().unwrap().flex.as_ref();
    assert!((flex.unwrap().length() - 4.0).abs() < 0.01);
    let _ = std::fs::remove_file(path);
}
