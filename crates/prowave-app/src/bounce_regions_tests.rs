use super::*;
use crate::model::{Note, TrackKind};
use prowave_engine::{AutoPoint, AutoTarget};
use std::sync::atomic::{AtomicBool, AtomicU64};

fn note(pitch: u8) -> Note {
    Note {
        start: 0.0,
        len: 1.0,
        pitch,
        vel: 100,
        ..Default::default()
    }
}

fn region(name: &str, start_bar: f32, pitch: u8) -> Region {
    Region {
        name: name.into(),
        start_bar,
        len_bars: 1.0,
        notes: vec![note(pitch)],
        controls: Vec::new(),
        folder: None,
        audio: None,
        params: Default::default(),
        auto: Default::default(),
        generated: None,
        aria: None,
        extra: Default::default(),
    }
}

/// An instrument track at -6 dB, panned right, with two regions.
fn song() -> Project {
    let mut p = Project::empty();
    p.tracks[0].regions = vec![region("Verse", 1.0, 60), region("Chorus", 3.0, 67)];
    p.tracks[0].name = "Keys".into();
    p.tracks[0].volume_db = -6.0;
    p.tracks[0].pan = 0.5;
    p.selected_track = 0;
    p
}

fn select(regions: &[(usize, usize)]) -> UiState {
    let mut s = UiState::new();
    s.tracks.selected = regions.first().copied();
    s.tracks.extra = regions.iter().skip(1).copied().collect();
    s
}

fn wait(p: &mut Project, s: &mut UiState) {
    let mut h = crate::ui_test::Harness::new(900.0, 600.0);
    while s.file_menu.in_regions.running() {
        h.frame(vec![], |ui| progress(&ui.ctx().clone(), p, s));
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

fn heard(p: &Project) -> Vec<f32> {
    crate::bounce::offline_mix(
        p.clone(),
        0.0,
        16.0,
        48_000,
        &AtomicU64::new(0),
        &AtomicBool::new(false),
    )
    .unwrap()
    .unwrap()
}

fn peak(samples: &[f32]) -> f32 {
    samples.iter().fold(0.0, |m, v| m.max(v.abs()))
}

/// Each bar is as loud on each side as it was. For a render that does not start with the song:
/// the synth's free-running oscillators are then at another phase.
fn assert_as_loud(before: &[f32], after: &[f32]) {
    assert!(peak(before) > 0.01, "something plays");
    let bar = 2 * 96_000;
    for (n, (a, b)) in before.chunks(bar).zip(after.chunks(bar)).enumerate() {
        for side in 0..2 {
            let rms = |v: &[f32]| {
                let sum: f32 = v.iter().skip(side).step_by(2).map(|x| x * x).sum();
                (sum / (v.len() / 2) as f32).sqrt()
            };
            let (a, b) = (rms(a), rms(b));
            assert!(
                (a - b).abs() <= a.max(1e-3) * 0.03,
                "bar {n} side {side}: {a} before, {b} after"
            );
        }
    }
}

/// The bounce sounds as what it replaced did, sample by sample: nothing was applied twice or
/// left out.
fn assert_sounds_alike(before: &[f32], after: &[f32]) {
    assert!(peak(before) > 0.01, "something plays");
    let difference: Vec<f32> = before.iter().zip(after).map(|(a, b)| a - b).collect();
    assert!(
        peak(&difference) < peak(before) * 0.02,
        "differs by {} of {}",
        peak(&difference),
        peak(before)
    );
}

#[test]
fn a_new_track_holds_each_region_and_sounds_as_before() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = song();
    let before = heard(&p);
    let mut s = select(&[(0, 0), (0, 1)]);
    assert_eq!(targets(&p, &s.tracks), [(0, 0), (0, 1)]);
    let options = options_for(&p, &targets(&p, &s.tracks));
    start(&p, &mut s, options, dir.path());
    wait(&mut p, &mut s);

    assert_eq!(p.tracks.len(), 2, "{:?}", s.status);
    let new = &p.tracks[1];
    assert_eq!(
        (new.name.as_str(), new.kind),
        ("Keys_bip", TrackKind::Audio)
    );
    assert_eq!((new.volume_db, new.pan), (0.0, 0.0), "printed in the files");
    let names: Vec<&str> = new.regions.iter().map(|r| r.name.as_str()).collect();
    assert_eq!(names, ["Verse_bip", "Chorus_bip"]);
    let starts: Vec<f32> = new.regions.iter().map(|r| r.start_bar).collect();
    assert_eq!(starts, [1.0, 3.0]);
    assert!(p.tracks[0].regions.iter().all(|r| r.params.mute));
    assert_eq!(s.tracks.selected, Some((1, 0)));
    assert_eq!(s.tracks.extra, [(1, 1)]);
    assert_as_loud(&before, &heard(&p));
}

#[test]
fn without_automation_the_new_track_takes_the_fader_and_the_region_can_go() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = song();
    let before = heard(&p);
    let mut s = select(&[(0, 1)]);
    let mut options = options_for(&p, &[(0, 1)]);
    assert_eq!(options.name, "Chorus_bip");
    options.name = "Printed".into();
    options.automation = false;
    options.source = Source::Delete;
    start(&p, &mut s, options, dir.path());
    wait(&mut p, &mut s);

    assert_eq!(p.tracks[0].regions.len(), 1, "{:?}", s.status);
    let new = &p.tracks[1];
    assert_eq!((new.volume_db, new.pan), (-6.0, 0.5));
    assert_eq!(new.regions[0].name, "Printed");
    assert_as_loud(&before, &heard(&p));
}

#[test]
fn an_audio_region_is_replaced_on_its_own_track_without_double_processing() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = song();
    let mut s = select(&[(0, 0), (0, 1)]);
    let options = options_for(&p, &[(0, 0), (0, 1)]);
    start(&p, &mut s, options, dir.path());
    wait(&mut p, &mut s);
    // Now an audio track; turn it down and give its first region some gain.
    p.tracks.remove(0);
    p.tracks[0].volume_db = -6.0;
    p.tracks[0].pan = -0.4;
    p.tracks[0].regions[0].params.gain_db = -3.0;
    let before = heard(&p);

    let mut s = select(&[(0, 0)]);
    let mut options = options_for(&p, &[(0, 0)]);
    options.destination = Destination::SameTrack;
    start(&p, &mut s, options, dir.path());
    wait(&mut p, &mut s);

    assert_eq!(p.tracks.len(), 1, "{:?}", s.status);
    assert_eq!(p.tracks[0].regions.len(), 2);
    assert_eq!(p.tracks[0].regions[0].name, "Verse_bip_bip");
    assert_eq!(p.tracks[0].regions[0].params.gain_db, 0.0, "in the file");
    assert_eq!(p.tracks[0].volume_db, -6.0);
    assert_sounds_alike(&before, &heard(&p));
}

#[test]
fn bounce_and_join_makes_one_region_that_the_strip_processes_once() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = song();
    // The second region's automation is not in the file, so the joined region keeps it.
    let fade = p.tracks[0].regions[1].auto.lane_mut(AutoTarget::Volume);
    fade.extend([AutoPoint::new(0.0, -6.0), AutoPoint::new(4.0, -12.0)]);
    let before = heard(&p);
    let mut s = select(&[(0, 1), (0, 0)]);
    join(&p, &mut s, dir.path());
    wait(&mut p, &mut s);

    assert_eq!(p.tracks.len(), 1, "{:?}", s.status);
    let regions = &p.tracks[0].regions;
    assert_eq!(regions.len(), 1, "{:?}", s.status);
    assert_eq!(
        (regions[0].name.as_str(), regions[0].start_bar),
        ("Verse", 1.0)
    );
    assert!(regions[0].len_bars >= 2.25, "{}", regions[0].len_bars);
    assert!(regions[0].audio.is_some() && regions[0].notes.is_empty());
    let points = regions[0].auto.lane(AutoTarget::Volume);
    assert_eq!(points.first().map(|p| p.value), Some(-6.0));
    assert_eq!(
        points.last().map(|p| (p.beat, p.value)),
        Some((12.0, -12.0))
    );
    assert_eq!(s.tracks.selected, Some((0, 0)));
    assert_sounds_alike(&before, &heard(&p));
}

#[test]
fn a_region_changed_during_the_render_is_left_alone() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = song();
    let mut s = select(&[(0, 0)]);
    let options = options_for(&p, &[(0, 0)]);
    start(&p, &mut s, options, dir.path());
    p.tracks[0].regions[0].notes[0].pitch = 61;
    wait(&mut p, &mut s);

    assert_eq!(p.tracks.len(), 1);
    assert!(p.tracks[0].regions.iter().all(|r| r.audio.is_none()));
    assert!(s.status.unwrap().contains("changed"));
}

#[test]
fn the_menu_entries_open_the_window_and_join_needs_regions() {
    let mut p = song();
    let mut s = UiState::new();
    assert!(!crate::menus::enabled("Regions in Place…", &p, &s));
    assert!(!crate::menus::enabled("Bounce and Join", &p, &s));
    s.tracks.selected = Some((0, 0));
    for label in ["Regions in Place…", "Bounce In Place"] {
        assert!(crate::menus::enabled(label, &p, &s), "{label}");
        s.file_menu.in_regions.dialog = None;
        crate::menus::apply(label, &mut p, &mut s);
        assert!(s.file_menu.in_regions.dialog.is_some(), "{label}");
    }
    // The window draws, and offers Same Track only for audio regions.
    let mut h = crate::ui_test::Harness::new(900.0, 600.0);
    h.settle(|ui| window(&ui.ctx().clone(), &p, &mut s));
    assert_eq!(
        s.file_menu.in_regions.dialog.unwrap().destination,
        Destination::NewTrack
    );
}
