use super::*;
use crate::model::{AudioRegion, TrackKind};
use crate::ViewState;
use prowave_engine::FlexMode;

fn note(start: f64, end: f64, pitch: f32) -> DetectedNote {
    DetectedNote {
        start,
        end,
        pitch,
        level: 0.8,
    }
}

#[test]
fn a_note_has_one_change_that_is_set_replaced_and_taken_away() {
    let n = note(1.0, 1.5, 60.2);
    let mut pitch = Vec::new();
    assert_eq!(shift_of(&pitch, &n), 0.0);
    set_shift(&mut pitch, &n, 2.0);
    assert_eq!(shift_of(&pitch, &n), 2.0);
    assert!((pitch_now(&pitch, &n) - 62.2).abs() < 1e-5);
    set_shift(&mut pitch, &n, -1.0);
    assert_eq!(pitch.len(), 1, "replaced, not added");
    assert_eq!(shift_of(&pitch, &n), -1.0);
    // Another note's change is not this one's.
    let other = note(2.0, 2.5, 64.0);
    set_shift(&mut pitch, &other, 3.0);
    assert_eq!(pitch.len(), 2);
    assert_eq!(shift_of(&pitch, &n), -1.0);
    assert!(pitch[0].start < pitch[1].start, "kept in time order");
    set_shift(&mut pitch, &n, 0.0);
    assert_eq!(pitch.len(), 1, "a change of none is taken away");
}

#[test]
fn note_names_count_octaves_as_the_piano_roll_does() {
    assert_eq!(note_name(60), "C3");
    assert_eq!(note_name(61), "C#3");
    assert_eq!(note_name(36), "C1");
    assert_eq!(note_name(0), "C-2");
}

fn rig(dir: &std::path::Path) -> (Project, ViewState) {
    let mut p = Project::empty();
    p.tracks.clear();
    p.add_track(TrackKind::Audio);
    let path = dir.join("a.wav");
    prowave_engine::write_wav(&path, &vec![0.1; 48_000 * 2 * 2], 48_000).unwrap();
    let file = prowave_engine::AudioFile::open(&path).unwrap();
    p.tracks[0].regions.push(crate::model::Region {
        name: "A".into(),
        start_bar: 1.0,
        len_bars: 1.0,
        notes: Vec::new(),
        controls: Vec::new(),
        folder: None,
        audio: Some(AudioRegion {
            file,
            peaks: Default::default(),
            flex: None,
            follow: None,
            start_frame: 0,
            len_frames: None,
        }),
        params: Default::default(),
        generated: None,
        aria: None,
        ..Default::default()
    });
    (p, ViewState::new())
}

#[test]
fn moving_a_note_makes_the_flex_edit_and_sets_its_pitch_move() {
    let dir = tempfile::tempdir().unwrap();
    let (mut p, _) = rig(dir.path());
    let n = note(0.5, 1.0, 60.0);
    assert!(apply(&mut p, (0, 0), &n, 2.0));
    let f = p.tracks[0].regions[0]
        .audio
        .as_ref()
        .unwrap()
        .flex
        .as_ref()
        .unwrap();
    assert_eq!(f.pitch.len(), 1);
    assert_eq!(f.pitch[0].semitones, 2.0);
    assert_eq!(f.mode, FlexMode::Monophonic);
    // The same move again changes nothing; back to none takes it away.
    assert!(!apply(&mut p, (0, 0), &n, 2.0));
    assert!(apply(&mut p, (0, 0), &n, 0.0));
    assert!(p.tracks[0].regions[0]
        .audio
        .as_ref()
        .unwrap()
        .flex
        .as_ref()
        .unwrap()
        .pitch
        .is_empty());
}

#[test]
fn cached_notes_follow_the_current_marker_map() {
    let dir = tempfile::tempdir().unwrap();
    let (mut p, mut s) = rig(dir.path());
    flex_edit::set_mode(&mut p, 0, 0, FlexMode::Monophonic);
    let a = p.tracks[0].regions[0].audio.as_mut().unwrap();
    let path = flex_edit::recording_path(a).to_path_buf();
    let f = a.flex.as_mut().unwrap();
    let source = [note(0.5, 1.0, 60.0)];
    s.crest.set_notes(0, 0, path.clone(), Ok(source.to_vec()));
    f.markers = flex_edit::markers_from([(1.0, 2.0)]);
    let notes = || {
        s.crest
            .heard_for((0, 0), &path)
            .unwrap()
            .result
            .as_ref()
            .unwrap()
    };
    assert_eq!(placed_notes(notes(), Some(f)), [note(1.0, 2.0, 60.0)]);
    f.markers[0].dst = 3.0;
    assert_eq!(placed_notes(notes(), Some(f)), [note(1.5, 3.0, 60.0)]);
    assert_eq!(placed_notes(notes(), None), source);
}

#[test]
fn the_editor_works_on_the_selected_audio_region_only() {
    let dir = tempfile::tempdir().unwrap();
    let (mut p, mut s) = rig(dir.path());
    assert!(!can_open(&p, &s), "nothing selected");
    s.tracks.select_only(0, 0);
    assert!(can_open(&p, &s));
    p.add_track(TrackKind::Instrument);
    let ri = p.add_empty_region(1, 1.0).unwrap();
    s.tracks.select_only(1, ri);
    assert!(!can_open(&p, &s), "a MIDI region has no audio");
    s.crest
        .set_notes(0, 0, PathBuf::from("x"), Ok(vec![note(0.0, 1.0, 60.0)]));
    assert!(s.crest.heard.is_some());
}
