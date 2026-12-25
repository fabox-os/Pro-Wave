use super::*;
use crate::model::{Note, Region, TrackKind};
use crate::waker::Waker;
use prowave_export::Normalize;
use std::path::Path;

fn song() -> Project {
    let mut p = Project::empty();
    let mut region = Region {
        name: "r".into(),
        start_bar: 2.0,
        len_bars: 1.0,
        notes: vec![Note {
            start: 0.0,
            len: 1.0,
            pitch: 60,
            vel: 100,
            ..Default::default()
        }],
        controls: Vec::new(),
        folder: None,
        audio: None,
        params: Default::default(),
        auto: Default::default(),
        generated: None,
        aria: None,
        extra: Default::default(),
    };
    p.tracks[0].regions = vec![region.clone()];
    p.tracks[0].name = "Keys".into();
    p.tracks[0].volume_db = -6.0;
    p.tracks[0].pan = 0.5;
    let t = p.add_track(TrackKind::Instrument);
    region.start_bar = 1.0;
    p.tracks[t].regions = vec![region];
    p.selected_track = 0;
    p
}

fn bounce(p: &mut Project, s: &mut ViewState, options: Options, dir: &Path) {
    start(p, s, options, dir);
    while s.file_menu.in_place.running() {
        poll(p, s, &Waker::default());
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

#[test]
fn a_new_audio_track_below_holds_the_bounce_and_the_source_is_muted() {
    let dir = tempfile::tempdir().unwrap();
    let (mut p, mut s) = (song(), ViewState::new());
    crate::menus::apply("Tracks in Place…", &mut p, &mut s);
    assert!(s.file_menu.in_place.is_open());
    let mut options = options_for(&p, &[0]);
    assert_eq!(options.name, "Keys_bip");
    options.name = "Printed keys".into();
    bounce(&mut p, &mut s, options, dir.path());

    assert_eq!(p.tracks.len(), 3, "{:?}", s.status);
    let new = &p.tracks[1];
    assert_eq!(
        (new.name.as_str(), new.kind),
        ("Printed keys", TrackKind::Audio)
    );
    assert_eq!((new.volume_db, new.pan), (0.0, 0.0), "printed in the file");
    assert!(p.tracks[0].mute && p.selected_track == 1);
    let region = &new.regions[0];
    assert_eq!(region.start_bar, 2.0, "where the original region was");
    assert!(
        region.len_bars > 0.25 && region.len_bars < 2.0,
        "the region and its release: {}",
        region.len_bars
    );
    let audio = region.audio.as_ref().unwrap();
    assert!(audio.file.path.starts_with(dir.path()));
    let peak = audio
        .file
        .read_stereo()
        .unwrap()
        .iter()
        .fold(0.0f32, |m, v| m.max(v.abs()));
    assert!(peak > 0.001);
}

#[test]
fn without_automation_the_fader_moves_to_the_new_track_and_the_source_can_go() {
    let dir = tempfile::tempdir().unwrap();
    let (mut p, mut s) = (song(), ViewState::new());
    s.tracks.track_extra = vec![1];
    assert_eq!(selected(&p, &s), [0, 1]);
    let mut options = options_for(&p, &[0, 1]);
    options.source = Source::Delete;
    options.automation = false;
    options.tail = false;
    options.normalize = Normalize::On;
    bounce(&mut p, &mut s, options, dir.path());

    assert_eq!(p.tracks.len(), 2, "{:?}", s.status);
    assert!(p.tracks.iter().all(|t| t.kind == TrackKind::Audio));
    assert_eq!(p.tracks[0].name, "Keys_bip");
    assert_eq!((p.tracks[0].volume_db, p.tracks[0].pan), (-6.0, 0.5));
    assert_eq!(
        p.tracks[0].regions[0].len_bars, 1.0,
        "cut at the region's end"
    );
    let audio = p.tracks[0].regions[0].audio.as_ref().unwrap();
    let samples = audio.file.read_stereo().unwrap();
    let peak = samples.iter().fold(0.0f32, |m, v| m.max(v.abs()));
    assert!((peak - 1.0).abs() < 1e-3, "normalized: {peak}");
    assert_eq!(s.tracks.selected_tracks(&p), [0, 1]);
}
