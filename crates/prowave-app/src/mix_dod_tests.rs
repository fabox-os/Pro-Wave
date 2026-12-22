//! The mixing tests of the Mixer phase: plug-in delay compensation proved by a null test, and a
//! 24-track mix with EQ, compression and automation on every strip. Both play real projects
//! through an offline engine, the way a bounce does.

use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64};
use std::sync::Arc;

use prowave_engine::{AudioFile, FxKind};

use crate::model::{AudioRegion, AutoPoint, Insert, Project, Region, SendSlot, TrackKind};

const SR: u32 = 48_000;
/// Two beats at 120 BPM.
const BEATS: f64 = 2.0;
const FRAMES: usize = SR as usize;

/// A repeatable noise of peak `level`.
fn noise(seed: u32, level: f32) -> Vec<f32> {
    let mut x = seed | 1;
    (0..FRAMES * 2)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            (x as f32 / u32::MAX as f32 * 2.0 - 1.0) * level
        })
        .collect()
}

/// A project of audio tracks, each playing its own file from bar 1.
fn project(dir: &Path, sounds: &[Vec<f32>]) -> Project {
    let mut p = Project::empty();
    p.tracks.clear();
    p.metronome = false;
    p.cycle = false;
    p.tempo = 120.0;
    p.tempo_changes.clear();
    for (k, sound) in sounds.iter().enumerate() {
        let path = dir.join(format!("{k}.wav"));
        prowave_engine::write_wav(&path, sound, SR).unwrap();
        let file = AudioFile::open(&path).unwrap();
        let i = p.add_track(TrackKind::Audio);
        p.tracks[i].regions.push(Region::from_audio(
            "take",
            1.0,
            0.5,
            AudioRegion::whole(file, Arc::default()),
        ));
    }
    p.song_rev += 1;
    p
}

fn render(p: &Project) -> Vec<f32> {
    let (rendered, cancel) = (AtomicU64::new(0), AtomicBool::new(false));
    crate::bounce::offline_mix(p.clone(), 0.0, BEATS, SR, &rendered, &cancel)
        .unwrap()
        .unwrap()
}

fn peak(x: &[f32]) -> f32 {
    x.iter().fold(0.0, |a, v| a.max(v.abs()))
}

fn limiter() -> Insert {
    Insert::new(FxKind::Limiter)
}

fn assert_nulls(p: &Project, what: &str) {
    let plan = crate::pdc::pdc_plan(p, SR as f32).strips;
    assert!(
        plan.iter().any(|d| *d != (0, 0)),
        "{what}: nothing to compensate {plan:?}"
    );
    let mix = render(p);
    // The first and last few milliseconds hold the delayed start and the cut-off end.
    let inside = &mix[2_000..mix.len() - 2_000];
    assert!(peak(inside) < 2e-5, "{what}: {}", peak(inside));
}

#[test]
fn pdc_null_test_on_direct_bus_and_send_paths() {
    let dir = tempfile::tempdir().unwrap();
    let sound = noise(7, 0.1);
    let inverted: Vec<f32> = sound.iter().map(|v| -v).collect();
    let both = [sound.clone(), inverted.clone()];
    // The signal itself is heard when it has nothing to cancel it.
    let alone = project(dir.path(), &both[..1]);
    assert!(peak(&render(&alone)) > 0.05);

    // A limiter (which looks ahead) on one of the two tracks.
    let mut p = project(dir.path(), &both);
    p.tracks[0].inserts = vec![limiter()];
    assert_nulls(&p, "insert");

    // The first track plays into a bus whose Aux strip has the limiter.
    let mut p = project(dir.path(), &both);
    p.tracks[0].output = 1;
    let aux = p.add_track(TrackKind::Aux);
    p.tracks[aux].aux_bus = 1;
    p.tracks[aux].inserts = vec![limiter()];
    assert_nulls(&p, "output to a bus");

    // The first track is heard only through a pre-fader send to that bus.
    let mut p = project(dir.path(), &both);
    p.tracks[0].volume_db = -96.0;
    p.tracks[0].sends = vec![SendSlot {
        bus: Some(1),
        level: std::f32::consts::FRAC_1_SQRT_2,
        pre: true,
        tap: Default::default(),
    }];
    let aux = p.add_track(TrackKind::Aux);
    p.tracks[aux].aux_bus = 1;
    p.tracks[aux].inserts = vec![limiter()];
    assert_nulls(&p, "send");

    // The first track goes through bus 1 to a strip that monitors it, has the limiter and
    // passes it on to bus 2, where the second track's send meets it.
    let mut p = project(dir.path(), &both);
    p.tracks[0].output = 1;
    p.tracks[1].volume_db = -96.0;
    p.tracks[1].sends = vec![SendSlot {
        bus: Some(2),
        level: std::f32::consts::FRAC_1_SQRT_2,
        pre: true,
        tap: Default::default(),
    }];
    let monitor = p.add_track(TrackKind::Audio);
    p.tracks[monitor].input = prowave_engine::InputSource::Bus(1);
    p.tracks[monitor].monitor = true;
    p.tracks[monitor].output = 2;
    p.tracks[monitor].inserts = vec![limiter()];
    let aux = p.add_track(TrackKind::Aux);
    p.tracks[aux].aux_bus = 2;
    assert_nulls(&p, "a monitored bus input into another bus");
}

#[test]
fn a_24_track_mix_with_eq_compression_and_automation_is_the_sum_of_its_tracks() {
    let dir = tempfile::tempdir().unwrap();
    let sounds: Vec<_> = (0..24).map(|k| noise(100 + k, 0.03)).collect();
    let mut p = project(dir.path(), &sounds);
    for (k, t) in p.tracks.iter_mut().enumerate() {
        let mut eq = Insert::new(FxKind::ChannelEq);
        // Turn one band up a little, a different one on each track.
        let gain = FxKind::ChannelEq
            .params()
            .iter()
            .enumerate()
            .filter(|(_, i)| i.name.contains("Gain"))
            .nth(k % 4)
            .map(|(n, _)| n)
            .unwrap();
        eq.params[gain] = 6.0;
        let mut comp = Insert::new(FxKind::Compressor);
        comp.params[0] = -30.0;
        t.inserts = vec![eq, comp];
        if k % 6 == 0 {
            // A look-ahead on some strips: the others must wait.
            t.inserts.push(limiter());
        }
        t.pan = (k as f32 / 23.0) * 2.0 - 1.0;
        t.auto.mode = crate::model::AutoMode::Read;
        t.auto.volume = vec![
            AutoPoint::new(0.0, -12.0),
            AutoPoint::new(1.0, 0.0),
            AutoPoint::new(2.0, -6.0 - k as f32 * 0.25),
        ];
    }
    let mix = render(&p);
    assert_eq!(mix.len(), FRAMES * 2);
    assert!(mix.iter().all(|v| v.is_finite()));
    let level = peak(&mix);
    assert!(level > 0.05 && level < 1.0, "{level}");
    // Every strip is in it once, in time: the tracks played one by one add up to the mix.
    let mut sum = vec![0.0f32; mix.len()];
    for k in 0..p.tracks.len() {
        let mut one = p.clone();
        one.tracks[k].solo = true;
        for (s, v) in sum.iter_mut().zip(render(&one)) {
            *s += v;
        }
    }
    let worst = mix
        .iter()
        .zip(&sum)
        .fold(0.0f32, |a, (m, s)| a.max((m - s).abs()));
    assert!(worst < 1e-4, "{worst}");
}
