
use super::*;
use crate::model::{Control, TrackKind};

fn note(start: f32, len: f32) -> Note {
    Note {
        start,
        len,
        pitch: 60,
        vel: 90,
        ..Default::default()
    }
}

fn midi_region() -> Region {
    let mut p = Project::empty();
    let t = p.add_track(TrackKind::Instrument);
    let r = p.add_midi_region(t, 1.0, 1.0).unwrap();
    let mut region = p.tracks[t].regions[r].clone();
    region.notes = vec![note(0.0, 1.0), note(3.0, 1.0)];
    region.controls = vec![Control {
        start: 2.0,
        num: 64,
        val: 127,
        chan: 0,
    }];
    region
}

#[test]
fn slide_drops_what_leaves_the_region_and_rotate_brings_it_round() {
    let region = midi_region();
    let (notes, controls) = slid(&region, 1.5, 4.0);
    assert_eq!(notes, vec![note(1.5, 1.0)]);
    assert_eq!(controls[0].start, 3.5);
    let (notes, controls) = rotated(&region, 1.5, 4.0);
    assert_eq!(notes, vec![note(0.5, 1.0), note(1.5, 1.0)]);
    assert_eq!(controls[0].start, 3.5);
    let (notes, _) = rotated(&region, -0.5, 4.0);
    assert_eq!(notes, vec![note(2.5, 1.0), note(3.5, 0.5)]);
}

fn audio(dir: &std::path::Path) -> AudioRegion {
    let path = dir.join("ramp.wav");
    let ramp: Vec<f32> = (0..1000).flat_map(|i| [i as f32 / 1000.0; 2]).collect();
    prowave_engine::write_wav(&path, &ramp, 48_000).unwrap();
    crate::audio_takes::region_of(prowave_engine::AudioFile::open(&path).unwrap())
}

#[test]
fn sliding_audio_shows_another_part_and_stops_at_the_ends() {
    let dir = tempfile::tempdir().unwrap();
    let mut a = audio(dir.path());
    (a.start_frame, a.len_frames) = (300, Some(400));
    assert_eq!(slid_audio(&a, 100).part(), (200, 400));
    assert_eq!(slid_audio(&a, -100).part(), (400, 400));
    assert_eq!(slid_audio(&a, 900).part(), (0, 400));
    assert_eq!(slid_audio(&a, -900).part(), (600, 400));
    (a.start_frame, a.len_frames) = (0, None);
    assert_eq!(slid_audio(&a, 50).len_frames, None, "nothing to slide to");
}

#[test]
fn rotating_audio_writes_the_turned_part_and_leaves_the_recording() {
    let dir = tempfile::tempdir().unwrap();
    let mut a = audio(dir.path());
    (a.start_frame, a.len_frames) = (100, Some(400));
    let turned = rotated_audio(&a, 100, "Vox", &dir.path().join("made")).unwrap();
    assert_eq!(turned.part(), (0, 400));
    let samples = turned.file.read_stereo().unwrap();
    // The last 100 frames of the part now come first.
    assert!((samples[0] - 0.4).abs() < 1e-3, "{}", samples[0]);
    assert!((samples[200] - 0.1).abs() < 1e-3, "{}", samples[200]);
    assert_eq!(a.file.read_stereo().unwrap().len(), 2000);
}
