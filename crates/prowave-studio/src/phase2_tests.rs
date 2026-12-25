//! Phase 2's definition of done: a Drummer, a Bass and a Keys track, quantized and bounced.
use crate::bounce::{offline_mix, song_span, Bounce, OFFLINE_RATE};
use crate::model::{Generator, Note, Project, Region, RegionParams, TrackKind};
use crate::transform::Preset;
use crate::ViewState;
use std::sync::atomic::{AtomicBool, AtomicU64};

/// A MIDI region of four bars holding `notes`, played `late` beats after the grid.
fn region(name: &str, late: f32, notes: &[(f32, u8, f32)]) -> Region {
    Region {
        name: name.into(),
        start_bar: 1.0,
        len_bars: 4.0,
        notes: notes
            .iter()
            .map(|&(start, pitch, len)| Note {
                start: start + late,
                len,
                pitch,
                vel: 100,
                ..Note::default()
            })
            .collect(),
        controls: Vec::new(),
        folder: None,
        generated: None,
        aria: None,
        audio: None,
        params: RegionParams::default(),
        ..Default::default()
    }
}

fn song() -> (Project, ViewState, [usize; 3]) {
    let mut p = Project::empty();
    let mut s = ViewState::new();

    let bass = p.add_track(TrackKind::Instrument);
    p.tracks[bass].name = "Bass".into();
    let line: Vec<_> = (0..8).map(|i| (i as f32 * 2.0, 36, 1.0)).collect();
    p.tracks[bass].regions = vec![region("Bass", 0.1, &line)];

    let keys = p.add_track(TrackKind::Instrument);
    p.tracks[keys].name = "Keys".into();
    let chords: Vec<_> = (0..4)
        .flat_map(|bar| [60, 64, 67].map(|pitch| (bar as f32 * 4.0 + 1.0, pitch, 1.5)))
        .collect();
    p.tracks[keys].regions = vec![region("Keys", -0.07, &chords)];

    let drums = p.add_track(TrackKind::Drummer);
    p.selected_track = drums;
    crate::menus::apply("New Drummer Region", &mut p, &mut s);
    let Some(g) = p.tracks[drums].regions[0].generated.as_mut() else {
        panic!("a Drummer region was made");
    };
    if let Generator::Drummer(d) = &mut g.source {
        d.follow = Some("Bass".into());
    }
    p.regenerate(drums, 0);
    (p, s, [drums, bass, keys])
}

fn mix(p: &Project) -> Vec<f32> {
    let (from, to) = song_span(p);
    let (done, cancel) = (AtomicU64::new(0), AtomicBool::new(false));
    offline_mix(p.clone(), from, to, OFFLINE_RATE, &done, &cancel)
        .ok()
        .flatten()
        .unwrap_or_default()
}

/// Seconds until track `ti`, on its own, is first heard.
fn onset(p: &Project, ti: usize) -> f64 {
    let mut alone = p.clone();
    for (i, t) in alone.tracks.iter_mut().enumerate() {
        t.mute = i != ti;
    }
    let first = mix(&alone)
        .chunks(2)
        .position(|f| f[0].abs().max(f[1].abs()) > 2e-3);
    first.map_or(f64::INFINITY, |f| f as f64 / f64::from(OFFLINE_RATE))
}

#[test]
fn drummer_bass_and_keys_are_quantized_and_bounced() {
    let (mut p, mut s, [drums, bass, keys]) = song();
    // The drummer's kick is where the (late) bass plays, on the nearest sixteenth.
    assert!(p.tracks[drums].regions[0]
        .notes
        .iter()
        .any(|n| n.pitch == 36 && (n.start - 2.0).abs() < 1e-3));
    let late = onset(&p, bass);

    for ti in [bass, keys] {
        s.transform.open_with(Some(Preset::Quantize));
        crate::transform_ui::apply_to(&mut p, &mut s, ti, 0);
        for n in &p.tracks[ti].regions[0].notes {
            assert_eq!((n.start * 4.0).fract(), 0.0, "on the sixteenth grid");
        }
    }
    // The bass was a tenth of a beat (50 ms) late.
    let moved = late - onset(&p, bass);
    assert!((0.035..0.065).contains(&moved), "moved {moved} s");

    // Every track is heard.
    for ti in [drums, bass, keys] {
        assert!(onset(&p, ti).is_finite(), "track {ti} is silent");
    }

    let Ok(dir) = tempfile::tempdir() else {
        panic!("no temporary folder");
    };
    let path = dir.path().join("song.wav");
    let (from, to) = song_span(&p);
    assert_eq!((from, to), (0.0, 16.0));
    let mut bounce = match Bounce::start(None, &mut p, from, to, path.clone()) {
        Ok(b) => b,
        Err(e) => panic!("{e}"),
    };
    let limit = std::time::Instant::now() + std::time::Duration::from_secs(120);
    while bounce.advance(&p) {
        assert!(std::time::Instant::now() < limit, "the bounce hangs");
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(matches!(bounce.finish(None, &mut p, true), Ok(Some(_))));
    let Ok(file) = prowave_engine::AudioFile::open(&path) else {
        panic!("the bounce cannot be read");
    };
    // Sixteen beats at 120 bpm.
    assert_eq!(file.frames, 8 * u64::from(OFFLINE_RATE));
    assert!(mix(&p).iter().any(|x| x.abs() > 0.05));
}
