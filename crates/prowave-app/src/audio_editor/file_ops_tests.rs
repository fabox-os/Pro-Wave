use super::*;
use crate::waker::Waker;

#[test]
fn edits_change_only_the_chosen_frames() {
    let source: Vec<f32> = [0.1, 0.2, 0.5, -0.5, 0.25, 0.25, 0.1, 0.1].to_vec();
    let run = |edit| {
        let mut x = source.clone();
        process(&mut x, 1..3, edit);
        assert_eq!(x[..2], source[..2]);
        assert_eq!(x[6..], source[6..]);
        x[2..6].to_vec()
    };
    assert_eq!(run(Edit::Normalize), [1.0, -1.0, 0.5, 0.5]);
    assert_eq!(run(Edit::Gain(-6.020_6))[0], 0.25);
    assert_eq!(run(Edit::FadeIn), [0.0, -0.0, 0.25, 0.25]);
    assert_eq!(run(Edit::FadeOut), [0.5, -0.5, 0.0, 0.0]);
    assert_eq!(run(Edit::Silence), [0.0; 4]);
    assert_eq!(run(Edit::Invert), [-0.5, 0.5, -0.25, -0.25]);
    assert_eq!(run(Edit::Reverse), [0.25, 0.25, 0.5, -0.5]);
    assert_eq!(run(Edit::RemoveDc), [0.125, -0.375, -0.125, 0.375]);
    // A range past the end does nothing wrong.
    let mut x = source.clone();
    process(&mut x, 9..20, Edit::Silence);
    assert_eq!(x, source);
}

#[test]
fn silence_and_bounds_are_found() {
    let mut pcm = vec![0.5f32; 2000];
    pcm[400..800].fill(0.0);
    assert_eq!(silence_after(&pcm, 0, 100), Some(200..400));
    assert_eq!(silence_after(&pcm, 0, 300), None);
    assert_eq!(silence_after(&pcm, 900, 10), None);
    let bounds = [0.0, 1.0, 2.0, 3.0];
    assert_eq!(step(&bounds, 1.0, true), Some(2.0));
    assert_eq!(step(&bounds, 1.0, false), Some(0.0));
    assert_eq!(step(&bounds, 3.0, true), None);
}

/// A project with one audio region: one second of a ramp at 8 kHz.
fn project() -> (Project, UiState) {
    static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("prowave-afe-{}-{n}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("ramp.wav");
    let pcm: Vec<f32> = (0..16_000).map(|i| (i / 2) as f32 / 16_000.0).collect();
    prowave_engine::write_wav(&path, &pcm, 8_000).unwrap();
    let mut p = Project::empty();
    crate::import::import_audio(&mut p, &path, &Waker::default()).unwrap();
    let t = p.tracks.len() - 1;
    let mut s = UiState::new();
    s.tracks.select_only(t, 0);
    (p, s)
}

fn samples(p: &Project, at: At) -> Vec<f32> {
    read(p, at).unwrap().1
}

#[test]
fn an_edit_writes_a_new_file_and_the_backup_brings_the_old_one_back() {
    let (mut p, mut s) = project();
    let at = (p.tracks.len() - 1, 0);
    let original = p.tracks[at.0].regions[0].audio.clone().unwrap();
    backup(&mut p, &mut s, at);
    select(&p, &mut s, at, 0.0, 0.5);
    apply(&mut p, &mut s, at, Edit::Silence);
    let now = p.tracks[at.0].regions[0].audio.clone().unwrap();
    assert_ne!(now.file.path, original.file.path);
    let pcm = samples(&p, at);
    assert!(pcm[..8_000].iter().all(|&x| x == 0.0));
    assert!(pcm[8_002] > 0.2);
    // The recording itself is as it was.
    assert_eq!(
        original.file.read_stereo().unwrap()[4_000],
        2_000.0 / 16_000.0
    );
    trim_file(&mut p, &mut s, at);
    assert_eq!(samples(&p, at).len(), 8_000);
    revert(&mut p, &mut s, at);
    let back = p.tracks[at.0].regions[0].audio.as_ref().unwrap();
    assert_eq!(back.file.path, original.file.path);
}

#[test]
fn a_new_region_and_a_moved_anchor() {
    let (mut p, mut s) = project();
    let at = (p.tracks.len() - 1, 0);
    select(&p, &mut s, at, 0.25, 0.75);
    new_region(&mut p, &mut s, at);
    let region = &p.tracks[at.0].regions[1];
    assert_eq!(region.audio.as_ref().unwrap().part(), (2_000, 4_000));
    // Unlocked, the region moves so the anchor keeps its place in the song.
    p.tracks[at.0].regions[0].start_bar = 3.0;
    move_anchor(&mut p, at, 0.5, false);
    let moved = p.region_start_beats(&p.tracks[at.0].regions[0]);
    assert!(
        (beat_of(&p, at, anchor(&p, at)) - 8.0).abs() < 1e-3,
        "{moved}"
    );
    move_anchor(&mut p, at, 0.0, true);
    assert!((p.region_start_beats(&p.tracks[at.0].regions[0]) - moved).abs() < 1e-6);
}
