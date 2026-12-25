use super::set_flex_mode;
use crate::model::{Project, TrackKind};
use crate::waker::Waker;
use prowave_engine::FlexMode;

#[test]
fn the_track_flex_mode_covers_its_regions_and_off_keeps_edited_ones() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.wav");
    prowave_engine::write_wav(&path, &vec![0.1; 9600], 48_000).unwrap();
    let file = prowave_engine::AudioFile::open(&path).unwrap();
    let mut p = Project::empty();
    let t = p.add_track(TrackKind::Audio);
    let audio = crate::audio_takes::region_of(file);
    for bar in [1.0, 3.0] {
        let r = crate::model::Region::from_audio("a", bar, 1.0, audio.clone());
        p.tracks[t].regions.push(r);
    }
    let waker = Waker::default();
    set_flex_mode(&mut p, t, Some(FlexMode::Slicing), &waker);
    let mode = |p: &Project, r: usize| {
        let audio = p.tracks[t].regions[r].audio.as_ref().unwrap();
        audio.flex.as_ref().map(|f| f.mode)
    };
    assert_eq!(mode(&p, 0), Some(FlexMode::Slicing));
    assert_eq!(p.tracks[t].params.flex_mode, Some(FlexMode::Slicing));
    let edited = p.tracks[t].regions[1].audio.as_mut().unwrap();
    let marker = prowave_engine::WarpPoint {
        src: 0.05,
        dst: 0.06,
    };
    edited.flex.as_mut().unwrap().markers.push(marker);
    set_flex_mode(&mut p, t, None, &waker);
    assert_eq!(mode(&p, 0), None);
    assert_eq!(mode(&p, 1), Some(FlexMode::Slicing));
}

#[test]
fn the_project_file_keeps_the_tracks_inputs_and_flex_mode() {
    let mut p = Project::empty();
    p.tracks[0].midi_in_port = Some("Pads".into());
    p.tracks[0].params.midi_in_channel = 10;
    p.tracks[0].params.flex_mode = Some(FlexMode::Speed);
    let (doc, _) = crate::project_io::to_doc(&p);
    let here = std::path::Path::new(".");
    let (q, _) = crate::project_io::from_doc(&doc, here, &Waker::default());
    assert_eq!(q.tracks[0].midi_in_port.as_deref(), Some("Pads"));
    assert_eq!(q.tracks[0].params.midi_in_channel, 10);
    assert_eq!(q.tracks[0].params.flex_mode, Some(FlexMode::Speed));
}
