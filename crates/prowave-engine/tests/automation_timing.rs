//! Automation and latency, sample by sample, on an offline engine playing a constant signal.

use prowave_engine::{
    AudioFile, AutoLane, AutoPoint, AutoTarget, ClipEdit, Command, Engine, FileSpan, Fx, FxKind,
    Handles, Song, TrackMix,
};

const SR: u32 = 48_000;
/// 120 BPM: one beat is this many samples.
const BEAT: usize = 24_000;
const LEVEL: f32 = 0.25;

/// An offline engine with one audio region of `LEVEL` (both channels) on strip 0.
fn engine(dir: &std::path::Path) -> Engine {
    let path = dir.join("level.wav");
    let frames = 4 * SR as usize;
    prowave_engine::write_wav(&path, &vec![LEVEL; frames * 2], SR).unwrap();
    let file = AudioFile::open(&path).unwrap();
    let mut engine = Engine::offline(SR).unwrap();
    let clip = engine.stream_span_in(&file, 0, 0.0, ClipEdit::default(), 1, FileSpan::default());
    let song = Song::new(vec![], vec![TrackMix::default()]).with_clips(vec![clip]);
    assert!(engine.send(Command::SetSong(Box::new(song))));
    assert!(engine.send(Command::SetMasterGain { linear: 1.0 }));
    engine
}

fn play(engine: &mut Engine, frames: usize) -> Vec<f32> {
    assert!(engine.send(Command::Play));
    let mut out = vec![0.0; frames * 2];
    engine.render_offline(&mut out).unwrap();
    out.iter().step_by(2).copied().collect()
}

fn lane(target: AutoTarget, points: Vec<AutoPoint>) -> AutoLane {
    AutoLane {
        track: 0,
        target,
        follow: true,
        offset: 0.0,
        points,
    }
}

fn db(x: f32) -> f32 {
    10f32.powf(x / 20.0)
}

fn first_below(out: &[f32], level: f32) -> Option<usize> {
    out.iter()
        .skip(100)
        .position(|x| *x < level)
        .map(|i| i + 100)
}

#[test]
fn a_step_in_the_fader_lane_moves_the_level_at_its_sample_without_a_click() {
    let dir = tempfile::tempdir().unwrap();
    let mut e = engine(dir.path());
    let points = vec![
        AutoPoint::new(0.0, 0.0),
        AutoPoint::new(1.0, 0.0),
        AutoPoint::new(1.0, -96.0),
    ];
    assert!(e.send(Command::SetAutomation(vec![lane(
        AutoTarget::Volume,
        points
    )])));
    let out = play(&mut e, BEAT + 200);
    let at = first_below(&out, LEVEL * 0.99).unwrap();
    assert!(at.abs_diff(BEAT) <= 1, "{at}");
    // Spread over about 32 samples: no jump bigger than 1/32 of the level.
    for pair in out[at - 2..at + 80].windows(2) {
        assert!((pair[0] - pair[1]).abs() <= LEVEL / 32.0 + 1e-4, "{pair:?}");
    }
    assert!(out[at + 40] < LEVEL * 0.001, "{}", out[at + 40]);
}

#[test]
fn a_ramp_is_read_at_every_sample() {
    let dir = tempfile::tempdir().unwrap();
    let mut e = engine(dir.path());
    let points = vec![AutoPoint::new(0.0, -20.0), AutoPoint::new(2.0, 0.0)];
    assert!(e.send(Command::SetAutomation(vec![lane(
        AutoTarget::Volume,
        points
    )])));
    let out = play(&mut e, 2 * BEAT);
    for at in [1000, 12_345, BEAT, 40_001] {
        let want = LEVEL * db(-20.0 + 20.0 * at as f32 / (2 * BEAT) as f32);
        assert!((out[at] - want).abs() < 1e-4, "{at}: {} {want}", out[at]);
    }
}

#[test]
fn handles_shape_the_stretch_the_engine_plays() {
    let dir = tempfile::tempdir().unwrap();
    let mut e = engine(dir.path());
    let mut from = AutoPoint::new(0.0, -20.0);
    from.handles = Some(Handles {
        x1: 0.7,
        y1: 0.0,
        x2: 0.3,
        y2: 1.0,
    });
    let h = from.handles.unwrap();
    let points = vec![from, AutoPoint::new(2.0, 0.0)];
    assert!(e.send(Command::SetAutomation(vec![lane(
        AutoTarget::Volume,
        points
    )])));
    let out = play(&mut e, 2 * BEAT);
    for at in [6_000, 24_000, 42_000] {
        let want = LEVEL * db(-20.0 + 20.0 * h.shape(at as f32 / (2 * BEAT) as f32));
        assert!((out[at] - want).abs() < 2e-4, "{at}: {} {want}", out[at]);
    }
}

#[test]
fn automation_waits_for_the_strips_look_ahead() {
    let dir = tempfile::tempdir().unwrap();
    let mut e = engine(dir.path());
    let fx = Fx::new(
        FxKind::Limiter,
        FxKind::Limiter.defaults(),
        false,
        SR as f32,
    );
    let look = fx.latency_samples();
    assert!(look > 16, "{look}");
    assert!(e.send(Command::SetInserts {
        track: 0,
        chain: Box::new(prowave_engine::Chain::new(vec![fx])),
    }));
    let points = vec![
        AutoPoint::new(0.0, 0.0),
        AutoPoint::new(1.0, 0.0),
        AutoPoint::new(1.0, -96.0),
    ];
    assert!(e.send(Command::SetAutomation(vec![lane(
        AutoTarget::Volume,
        points
    )])));
    let out = play(&mut e, BEAT + 2 * look + 200);
    // The audio of beat 1 comes out `look` samples late; the fader moves as it does.
    let at = first_below(&out[look + 100..], out[look + 1000] * 0.99).unwrap() + look + 100;
    assert!(at.abs_diff(BEAT + look) <= 2, "{at} {}", BEAT + look);
}

#[test]
fn the_metronome_waits_for_the_latency_of_the_mix() {
    let click_at = |latent: bool| {
        let mut e = Engine::offline(SR).unwrap();
        assert!(e.send(Command::SetSong(Box::new(Song::new(
            vec![],
            vec![TrackMix::default()]
        )))));
        let mut look = 0;
        if latent {
            let fx = Fx::new(
                FxKind::Limiter,
                FxKind::Limiter.defaults(),
                false,
                SR as f32,
            );
            look = fx.latency_samples();
            assert!(e.send(Command::SetInserts {
                track: 0,
                chain: Box::new(prowave_engine::Chain::new(vec![fx])),
            }));
        }
        assert!(e.send(Command::SetMetronome { on: true }));
        let out = play(&mut e, 2 * BEAT);
        let at = out
            .iter()
            .skip(BEAT - 100)
            .position(|x| x.abs() > 1e-3)
            .unwrap()
            + BEAT
            - 100;
        (at, look)
    };
    let (plain, _) = click_at(false);
    let (late, look) = click_at(true);
    assert_eq!(late, plain + look);
}
