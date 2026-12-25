//! Parameter moves reach a CLAP plug-in at their frame, both in this process and in a process
//! of its own. The C fixture follows its events to the frame, as CLAP asks.

use prowave_plugin_host::{
    load, load_sandboxed, scan_file, Format, Instance, MidiEvent, PluginInfo, Processor,
};
use std::path::Path;

mod common;

fn fixture(instrument: bool) -> Option<PluginInfo> {
    let path = common::fixture_path()?;
    let found = scan_file(Format::Clap, Path::new(path)).expect("the test plug-ins scan");
    found.into_iter().find(|i| i.instrument == instrument)
}

/// The plug-in loaded here and in its own process.
fn both(instrument: bool) -> Vec<(&'static str, Instance)> {
    let Some(info) = fixture(instrument) else {
        return Vec::new();
    };
    let program = Path::new(env!("CARGO_BIN_EXE_prowave-plugin-host"));
    vec![
        ("in this process", load(&info, 48_000.0, 128).expect("load")),
        (
            "in its own process",
            load_sandboxed(&info, 48_000.0, 128, program).expect("the process starts"),
        ),
    ]
}

/// A processor that waits for each block: the test looks at frames, and a busy machine may
/// answer later than the audio thread's deadline, which passes the block dry.
fn waiting(instance: &Instance) -> Processor {
    let mut processor = instance.processor();
    processor.set_offline(true);
    processor
}

#[test]
fn an_effects_parameter_moves_at_its_frame() {
    for (place, instance) in both(false) {
        let mut processor = waiting(&instance);
        assert!(processor.sample_accurate(), "{place}: CLAP says when");
        // Out of order on purpose: the plug-in gets them by frame. "Gain" at half is 1.
        processor.set_param_at(96, 0, 1.0);
        processor.set_param_at(10, 0, 0.0);
        processor.set_param_at(40, 0, 0.25);
        let (mut l, mut r) = ([0.5f32; 128], [0.5f32; 128]);
        processor.process(&mut l, &mut r);
        let expected: Vec<f32> = (0..128)
            .map(|i| match i {
                0..10 => 0.5,
                10..40 => 0.0,
                40..96 => 0.25,
                _ => 1.0,
            })
            .collect();
        assert_eq!(l.to_vec(), expected, "{place}");
        assert_eq!(l, r, "{place}");

        // The last value holds, and a move past the block's end happens at its last frame.
        processor.set_param_at(5000, 0, 0.5);
        let (mut l, mut r) = ([0.5f32; 64], [0.5f32; 64]);
        processor.process(&mut l, &mut r);
        assert!(l[..63].iter().all(|s| *s == 1.0), "{place}");
        assert_eq!(l[63], 0.5, "{place}");
    }
}

#[test]
fn an_instruments_parameter_moves_at_its_frame_among_its_notes() {
    for (place, instance) in both(true) {
        let mut processor = waiting(&instance);
        // A note on A 440 at frame 16, "Level" down to a quarter at frame 64.
        processor.send_midi(MidiEvent::note_on(16, 0, 69, 127));
        processor.set_param_at(64, 0, 0.25);
        let (mut l, mut r) = ([0.0f32; 128], [0.0f32; 128]);
        processor.process(&mut l, &mut r);
        let tone = |i: usize| {
            let at = (i as f64 - 16.0) * 440.0 / 48_000.0;
            (at * std::f64::consts::TAU).cos() as f32
        };
        assert!(l[..16].iter().all(|s| *s == 0.0), "{place}");
        for (i, sample) in l.iter().enumerate().skip(16) {
            let level = if i < 64 { 1.0 } else { 0.25 };
            let want = tone(i) * level;
            assert!(
                (sample - want).abs() < 1e-5,
                "{place} {i}: {sample} for {want}"
            );
        }
    }
}
