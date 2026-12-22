//! The compiled C fixture's effect: a CLAP gain with parameters, a latency and a state.

use prowave_plugin_host::{load, scan_file, Format, PluginInfo, SongPosition};
use std::path::Path;

mod common;

/// The fixture's entry in a scan, or `None` when the build had no C compiler (not allowed in CI).
fn fixture() -> Option<PluginInfo> {
    let path = common::fixture_path()?;
    let found = scan_file(Format::Clap, Path::new(path)).expect("the test plug-in scans");
    assert_eq!(found.len(), 2, "the effect and the instrument");
    assert!(!found[0].instrument);
    found.into_iter().next()
}

#[test]
fn scans_loads_and_processes() {
    let Some(info) = fixture() else {
        return;
    };
    assert_eq!(info.id, "org.prowave.test-gain");
    assert_eq!(info.name, "Test Gain");
    assert_eq!(info.vendor, "Pro Wave");

    let instance = load(&info, 48_000.0, 64).expect("load");
    assert_eq!(instance.params().len(), 5);
    assert_eq!(instance.params()[0].name, "Gain");
    assert_eq!(instance.params()[0].default, 0.5);
    assert_eq!(instance.param(0), 0.5);
    assert_eq!(instance.param_text(0), "loud");
    assert_eq!(instance.latency_samples(), 7);

    let mut processor = instance.processor();
    let mut left = [0.5f32; 64];
    let mut right = [-0.25f32; 64];
    processor.process(&mut left, &mut right);
    assert_eq!((left[0], right[63]), (0.5, -0.25), "the default gain is 1");

    // A move on the main thread is heard at the next block.
    instance.set_param(0, 0.25);
    assert_eq!(instance.param(0), 0.25);
    assert_eq!(instance.param_text(0), "quiet");
    processor.process(&mut left, &mut right);
    assert_eq!((left[0], right[63]), (0.25, -0.125));

    // Automation on the audio thread, through a second handle on the same plug-in.
    let mut other = processor.clone();
    other.set_param_norm(0, 1.0);
    let mut l = [0.5f32; 16];
    let mut r = [0.5f32; 16];
    other.process(&mut l, &mut r);
    assert_eq!((l[0], r[15]), (1.0, 1.0));
}

#[test]
fn state_round_trips() {
    let Some(info) = fixture() else {
        return;
    };
    let a = load(&info, 44_100.0, 32).expect("load");
    a.set_param(0, 0.75);
    let (mut l, mut r) = ([1.0f32; 32], [1.0f32; 32]);
    a.processor().process(&mut l, &mut r);
    let state = a.save_state().expect("the plug-in has a state");
    assert_eq!(state, 1.5f64.to_ne_bytes());

    let b = load(&info, 44_100.0, 32).expect("load");
    assert!(b.load_state(&state));
    assert_eq!(
        b.param(0),
        0.75,
        "the parameters are read again after a load"
    );
    assert!(!b.load_state(&[1, 2, 3]), "a short state is refused");
}

#[test]
fn bad_input_is_an_error_not_a_crash() {
    let missing = Path::new("/nonexistent/none.clap");
    assert!(scan_file(Format::Clap, missing).is_err());
    assert!(scan_file(Format::Vst3, missing).is_err());
    let Some(mut info) = fixture() else {
        return;
    };
    info.id = "org.prowave.unknown".into();
    assert!(load(&info, 48_000.0, 64).is_err());
    info.format = Format::Vst3;
    info.id = "not hexadecimal".into();
    assert!(load(&info, 48_000.0, 64).is_err());
}

/// The numbers the fixture writes into the left channel when its "Probe" parameter is on: the
/// transport event it was given with the block (see `fixture.c`).
struct Probe {
    tempo: f32,
    beats: f32,
    seconds: f32,
    sig: (f32, f32),
    bar: f32,
    bar_start: f32,
    flags: u32,
    cycle: (f32, f32),
}

fn probe(left: &[f32]) -> Probe {
    Probe {
        tempo: left[0],
        beats: left[1],
        seconds: left[2],
        sig: (left[3], left[4]),
        bar: left[5],
        bar_start: left[6],
        flags: left[7] as u32,
        cycle: (left[8], left[9]),
    }
}

/// `CLAP_TRANSPORT_*`: tempo, beats, seconds, signature, playing, recording, loop.
const HAS_ALL: u32 = 1 | 2 | 4 | 8;
const PLAYING: u32 = 16;
const RECORDING: u32 = 32;
const LOOPING: u32 = 64;

#[test]
fn the_plug_in_is_told_where_the_song_is() {
    let Some(info) = fixture() else {
        return;
    };
    let instance = load(&info, 48_000.0, 64).expect("load");
    assert_eq!(instance.params()[3].name, "Probe");
    instance.set_param(3, 1.0);
    let mut processor = instance.processor();
    let (mut left, mut right) = ([0.0f32; 64], [0.0f32; 64]);

    // Before it is told anything the song is stopped at the start, at 120 in 4/4.
    processor.process(&mut left, &mut right);
    let p = probe(&left);
    assert_eq!(
        (p.tempo, p.beats, p.seconds, p.sig),
        (120.0, 0.0, 0.0, (4.0, 4.0))
    );
    assert_eq!(p.flags, HAS_ALL, "stopped");

    // A song playing in a loop, in 7/8, at 90.
    processor.set_position(&SongPosition {
        playing: true,
        recording: true,
        beat: 37.25,
        seconds: 24.833_333,
        tempo: 90.0,
        sig_num: 7,
        sig_den: 8,
        bar_start: 35.0,
        bar_number: 10,
        cycle: Some((32.0, 48.0)),
    });
    processor.process(&mut left, &mut right);
    let p = probe(&left);
    assert_eq!((p.tempo, p.beats, p.sig), (90.0, 37.25, (7.0, 8.0)));
    assert!((p.seconds - 24.833_333).abs() < 1e-3, "{}", p.seconds);
    assert_eq!((p.bar, p.bar_start, p.cycle), (10.0, 35.0, (32.0, 48.0)));
    assert_eq!(p.flags, HAS_ALL | PLAYING | RECORDING | LOOPING);

    // The next block is told again: a new position replaces the last one.
    processor.set_position(&SongPosition {
        playing: false,
        beat: 2.0,
        seconds: 1.0,
        ..SongPosition::default()
    });
    processor.process(&mut left, &mut right);
    let p = probe(&left);
    assert_eq!((p.beats, p.flags), (2.0, HAS_ALL));
}

#[test]
fn nonsense_positions_reach_the_plug_in_made_sensible() {
    let Some(info) = fixture() else {
        return;
    };
    let instance = load(&info, 48_000.0, 64).expect("load");
    instance.set_param(3, 1.0);
    let mut processor = instance.processor();
    processor.set_position(&SongPosition {
        beat: f64::NAN,
        seconds: f64::INFINITY,
        tempo: -5.0,
        sig_num: 0,
        sig_den: 0,
        cycle: Some((f64::NAN, 4.0)),
        ..SongPosition::default()
    });
    let (mut left, mut right) = ([0.0f32; 64], [0.0f32; 64]);
    processor.process(&mut left, &mut right);
    let p = probe(&left);
    assert!(p.beats.is_finite() && p.seconds.is_finite());
    assert_eq!((p.tempo, p.sig), (1.0, (1.0, 4.0)));
    assert_eq!(p.flags & LOOPING, 0, "a loop that is not one is left out");
}
