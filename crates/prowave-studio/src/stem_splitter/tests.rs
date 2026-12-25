use super::*;
use crate::ViewState;
use std::time::{Duration, Instant};

fn project(dir: &Path) -> (Project, ViewState) {
    let wav = dir.join("song.wav");
    let samples: Vec<f32> = (0..96_000)
        .flat_map(|i| {
            let t = i as f32 / 48_000.0;
            let x = 0.3 * (std::f32::consts::TAU * 80.0 * t).sin();
            [x, x]
        })
        .collect();
    write_wav(&wav, &samples, 48_000).unwrap();
    let mut p = Project::empty();
    p.tracks.clear();
    crate::import::import_audio(&mut p, &wav, &Waker::default()).unwrap();
    let mut s = ViewState::new();
    s.tracks.select_only(0, 0);
    (p, s)
}

#[test]
fn nothing_is_added_when_the_split_region_is_gone() {
    let dir = tempfile::tempdir().unwrap();
    let (mut p, mut s) = project(dir.path());
    apply("Stem Splitter…", &mut p, &mut s);
    let source = s.stems.target.clone().unwrap();
    p.tracks[0].regions.clear();
    let files = vec![(Stem::Bass, source.path.clone())];
    assert!(place(&mut p, &source, &files, &Waker::default()).is_err());
    assert_eq!(p.tracks.len(), 1);
}

#[test]
fn a_split_adds_a_folder_of_stems_and_mutes_the_source() {
    let dir = tempfile::tempdir().unwrap();
    let (mut p, mut s) = project(dir.path());
    apply("Stem Splitter…", &mut p, &mut s);
    let source = s.stems.target.clone().unwrap();
    let keep = [true, true, true, false];
    s.stems.job = Some(start(source, keep, dir.path().join("stems")).unwrap());
    let waker = Waker::default();
    let until = Instant::now() + Duration::from_secs(120);
    while s.stems.job.is_some() && Instant::now() < until {
        collect(&mut p, &mut s, &waker);
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(s.stems.error, None);
    assert!(!s.stems.is_open(), "done: the window closes");
    assert!(p.tracks[0].regions[0].params.mute);
    let names: Vec<&str> = p.tracks.iter().map(|t| t.name.as_str()).collect();
    assert_eq!(names, ["song", "song stems", "Vocals", "Drums", "Bass"]);
    assert_eq!(p.tracks[1].kind, TrackKind::Folder);
    let source_frames = p.tracks[0].regions[0].audio.as_ref().unwrap().file.frames;
    for t in &p.tracks[2..] {
        let region = &t.regions[0];
        assert_eq!(region.audio.as_ref().unwrap().file.frames, source_frames);
        assert_eq!(region.start_bar, p.tracks[0].regions[0].start_bar);
        assert!(t.indent > p.tracks[1].indent);
    }
}

#[test]
fn it_is_greyed_without_an_audio_region_and_opens_on_one() {
    let dir = tempfile::tempdir().unwrap();
    let (mut p, mut s) = project(dir.path());
    assert!(enabled("Stem Splitter…", &p, &s));
    apply("Stem Splitter…", &mut p, &mut s);
    assert!(s.stems.is_open());
    assert!(s.stems.is_open());

    let (demo, none) = (Project::demo(), ViewState::new());
    assert!(!enabled("Stem Splitter…", &demo, &none));
}
