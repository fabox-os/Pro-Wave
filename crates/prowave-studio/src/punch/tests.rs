use super::*;
use crate::model::{Region, TrackKind};
use crate::ViewState;

#[test]
fn turning_autopunch_on_gives_it_a_range() {
    let mut p = Project::empty();
    let mut s = ViewState::new();
    (p.cycle_start, p.cycle_end) = (8.0, 16.0);
    assert_eq!(range(&p), None);
    apply("Autopunch", &mut p, &mut s);
    assert_eq!(range(&p), Some((8.0, 16.0)));
    apply("Autopunch", &mut p, &mut s);
    assert_eq!(range(&p), None);
}

#[test]
fn the_punched_recording_takes_the_place_of_what_was_there() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("old.wav");
    prowave_engine::write_wav(&path, &vec![0.1; 48_000 * 8 * 2], 48_000).unwrap();
    let audio = crate::audio_takes::region_of(prowave_engine::AudioFile::open(&path).unwrap());
    let mut p = Project::empty();
    let t = p.add_track(TrackKind::Audio);
    // 120 BPM: the old region covers bars 1 to 4 (8 s).
    let region =
        |start: f32, len: f32, name: &str| Region::from_audio(name, start, len, audio.clone());
    p.tracks[t].regions = vec![region(1.0, 4.0, "old"), region(2.0, 1.0, "new")];
    let at = replace(&mut p, t, 1);
    let mut spans: Vec<(String, f32, f32)> = p.tracks[t]
        .regions
        .iter()
        .map(|r| (r.name.clone(), r.start_bar, r.len_bars))
        .collect();
    spans.sort_by(|a, b| a.1.total_cmp(&b.1));
    assert_eq!(p.tracks[t].regions[at].name, "new");
    assert_eq!(spans.len(), 3, "{spans:?}");
    assert_eq!(spans[1].0, "new");
    assert!((spans[0].2 - 1.0).abs() < 1e-3 && (spans[2].1 - 3.0).abs() < 1e-3);
}
