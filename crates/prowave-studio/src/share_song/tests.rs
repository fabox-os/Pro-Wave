use super::*;
use crate::bounce_output::FileKind;
use crate::model::Project;
use crate::ViewState;

#[test]
fn a_song_without_regions_cannot_be_shared() {
    let (p, s) = (Project::empty(), ViewState::new());
    assert!(!crate::menus::enabled("Song to File…", &p, &s));
}

#[test]
fn both_entries_open_their_dialog_and_render_the_whole_mix() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = Project::empty();
    let mut region = crate::model::Region {
        name: "r".into(),
        start_bar: 2.0,
        len_bars: 1.0,
        notes: vec![crate::model::Note {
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
    p.tracks[0].regions.push(region.clone());
    region.start_bar = 1.0;
    let mut s = ViewState::new();
    for (label, mobile, kind) in [
        ("Song to File…", false, FileKind::Wave),
        ("Song to Mobile Device…", true, FileKind::Flac),
    ] {
        crate::menus::apply(label, &mut p, &mut s);
        let o = s.file_menu.share.dialog.clone().unwrap();
        assert_eq!((o.mobile, o.kind), (mobile, kind));
        s.file_menu.share.dialog = None;
    }
    let path = dir.path().join("Song.flac");
    start(&p, &mut s, path.clone());
    while s.file_menu.share.running() {
        poll(&mut s);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    let file = prowave_engine::AudioFile::open(&path).unwrap();
    // Bars 1 to 3 (start to the bar after the last region) at 120 bpm: 6 s.
    assert_eq!(
        file.frames,
        6 * u64::from(file.sample_rate),
        "{:?}",
        s.status
    );
    assert_eq!(&std::fs::read(&path).unwrap()[..4], b"fLaC");
    // An MP3 goes through ffmpeg, where there is one.
    if crate::bounce_encode::encoder().is_some() {
        let path = dir.path().join("Song.mp3");
        start(&p, &mut s, path.clone());
        while s.file_menu.share.running() {
            poll(&mut s);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let file = prowave_engine::AudioFile::open(&path).unwrap();
        let seconds = file.frames as f64 / f64::from(file.sample_rate);
        assert!((5.9..6.2).contains(&seconds), "{seconds} {:?}", s.status);
    }
}
