//! The compiled C fixture's instrument: notes and controllers reach it at their frame, both in
//! this process and in a process of its own.

use prowave_plugin_host::{
    load, load_sandboxed, scan_file, Format, Instance, MidiEvent, PluginInfo, Processor,
};
use std::path::Path;

mod common;

fn synth() -> Option<PluginInfo> {
    let path = common::fixture_path()?;
    let found = scan_file(Format::Clap, Path::new(path)).expect("the test plug-ins scan");
    let synth = found.into_iter().find(|i| i.instrument)?;
    assert_eq!(synth.name, "Test Synth");
    Some(synth)
}

fn program() -> &'static Path {
    Path::new(env!("CARGO_BIN_EXE_prowave-plugin-host"))
}

/// The loaded instrument, here or in its own process.
fn both() -> Vec<(&'static str, Instance)> {
    let Some(info) = synth() else {
        return Vec::new();
    };
    vec![
        ("in this process", load(&info, 48_000.0, 128).expect("load")),
        (
            "in its own process",
            load_sandboxed(&info, 48_000.0, 128, program()).expect("the process starts"),
        ),
    ]
}

/// A processor that waits for each block: these tests look at frames, and a busy machine may
/// answer later than the audio thread's deadline, which passes the block dry.
fn waiting(instance: &Instance) -> Processor {
    let mut processor = instance.processor();
    processor.set_offline(true);
    processor
}

/// The first frame that is not silent.
fn onset(block: &[f32]) -> Option<usize> {
    block.iter().position(|s| s.abs() > 1e-6)
}

#[test]
fn a_note_sounds_from_its_frame_and_stops_at_its_end() {
    for (place, instance) in both() {
        let mut processor = waiting(&instance);
        let (mut l, mut r) = ([0.0f32; 128], [0.0f32; 128]);
        processor.process(&mut l, &mut r);
        assert_eq!(onset(&l), None, "{place}: nothing is held");

        processor.send_midi(MidiEvent::note_on(40, 0, 69, 127));
        processor.process(&mut l, &mut r);
        assert_eq!(onset(&l), Some(40), "{place}: the note starts at its frame");
        assert!((l[40] - 1.0).abs() < 1e-6, "{place}: {}", l[40]);
        assert_eq!(l, r, "{place}");

        processor.send_midi(MidiEvent::note_off(10, 0, 69));
        let (mut l, mut r) = ([0.0f32; 128], [0.0f32; 128]);
        processor.process(&mut l, &mut r);
        assert_eq!(onset(&l), Some(0), "{place}");
        assert!(l[10..].iter().all(|s| *s == 0.0), "{place}: it stops");
    }
}

#[test]
fn a_held_note_has_its_pitch() {
    for (place, instance) in both() {
        let mut processor = waiting(&instance);
        processor.send_midi(MidiEvent::note_on(0, 0, 69, 100));
        // One second of A 440: its sign changes 880 times.
        let mut last = 0.0f32;
        let mut changes = 0;
        for _ in 0..375 {
            let (mut l, mut r) = ([0.0f32; 128], [0.0f32; 128]);
            processor.process(&mut l, &mut r);
            for s in l {
                if last != 0.0 && (s > 0.0) != (last > 0.0) {
                    changes += 1;
                }
                last = s;
            }
        }
        assert!((878..=881).contains(&changes), "{place}: {changes}");
    }
}

#[test]
fn controllers_reach_the_instrument() {
    for (place, instance) in both() {
        let mut processor = waiting(&instance);
        processor.send_midi(MidiEvent::control(0, 0, 7, 0));
        processor.send_midi(MidiEvent::note_on(0, 0, 69, 127));
        let (mut l, mut r) = ([0.0f32; 128], [0.0f32; 128]);
        processor.process(&mut l, &mut r);
        assert_eq!(onset(&l), None, "{place}: volume 0");
        processor.send_midi(MidiEvent::control(64, 0, 7, 127));
        processor.process(&mut l, &mut r);
        assert_eq!(onset(&l), Some(64), "{place}");
    }
}

#[test]
fn an_instrument_keeps_its_parameters_and_state() {
    for (place, instance) in both() {
        assert_eq!(instance.params()[0].name, "Level", "{place}");
        let mut processor = waiting(&instance);
        processor.set_param_norm(0, 0.5);
        processor.send_midi(MidiEvent::note_on(0, 0, 69, 127));
        let (mut l, mut r) = ([0.0f32; 128], [0.0f32; 128]);
        processor.process(&mut l, &mut r);
        assert!((l[0] - 0.5).abs() < 1e-6, "{place}: {}", l[0]);
        let state = instance.save_state().expect("a state");
        assert_eq!(state, 0.5f64.to_ne_bytes(), "{place}");
    }
}

#[test]
fn a_note_that_crashes_the_instrument_costs_only_its_sound() {
    let Some(info) = synth() else {
        return;
    };
    let instance = load_sandboxed(&info, 48_000.0, 128, program()).expect("starts");
    let mut processor = waiting(&instance);
    // Key 0 makes the fixture abort in its process callback.
    processor.send_midi(MidiEvent::note_on(0, 0, 0, 100));
    let (mut l, mut r) = ([0.0f32; 128], [0.0f32; 128]);
    processor.process(&mut l, &mut r);
    let until = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while !instance.crashed() {
        assert!(std::time::Instant::now() < until, "the crash is noticed");
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    processor.process(&mut l, &mut r);
    assert!(l.iter().all(|s| *s == 0.0), "silence");
}

/// How often the left channel changes its sign in a second of blocks, and its peak.
fn second(processor: &mut Processor) -> (usize, f32) {
    let (mut last, mut changes, mut peak) = (0.0f32, 0, 0.0f32);
    for _ in 0..375 {
        let (mut l, mut r) = ([0.0f32; 128], [0.0f32; 128]);
        processor.process(&mut l, &mut r);
        for s in l {
            peak = peak.max(s.abs());
            if last != 0.0 && (s > 0.0) != (last > 0.0) {
                changes += 1;
            }
            last = s;
        }
    }
    (changes, peak)
}

#[test]
fn a_member_channels_bend_and_pressure_reach_its_note_alone() {
    for (place, instance) in both() {
        let mut processor = waiting(&instance);
        // MPE channel 2: bent an octave up (12 of 48 semitones) before the note starts.
        processor.send_midi(MidiEvent::new(0, [0xE1, 0, 80]));
        processor.send_midi(MidiEvent::note_on(0, 1, 69, 127));
        let (changes, peak) = second(&mut processor);
        assert!((1756..=1762).contains(&changes), "{place}: {changes}");
        assert!((peak - 1.0).abs() < 0.01, "{place}: {peak}");

        // Full pressure on that channel doubles the fixture's level; the channel's own wheel
        // does not tune it, as CLAP's note expressions are per note.
        processor.send_midi(MidiEvent::new(0, [0xD1, 127, 0]));
        processor.send_midi(MidiEvent::new(0, [0xE2, 0, 0]));
        let (changes, peak) = second(&mut processor);
        assert!((1756..=1762).contains(&changes), "{place}: {changes}");
        assert!((peak - 2.0).abs() < 0.02, "{place}: {peak}");
        processor.send_midi(MidiEvent::note_off(0, 1, 69));
    }
}

#[test]
fn a_further_output_pair_is_read_beside_the_main_one() {
    for (place, instance) in both() {
        assert_eq!(instance.extra_outputs(), 1, "{place}");
        let mut processor = waiting(&instance);
        assert_eq!(processor.extra_outputs(), 1, "{place}");
        processor.send_midi(MidiEvent::note_on(40, 0, 69, 127));
        let (mut l, mut r) = ([0.0f32; 128], [0.0f32; 128]);
        processor.process(&mut l, &mut r);
        // The fixture's outputs 3-4 are a quarter and a half of its main one.
        let (mut a, mut b) = ([9.0f32; 128], [9.0f32; 128]);
        processor.extra_output(0, &mut a, &mut b);
        assert_eq!(onset(&a), Some(40), "{place}");
        for i in 0..128 {
            assert!((a[i] - 0.25 * l[i]).abs() < 1e-6, "{place}: {i}");
            assert!((b[i] - 0.5 * l[i]).abs() < 1e-6, "{place}: {i}");
        }
        processor.extra_output(1, &mut a, &mut b);
        assert!(
            a.iter().chain(&b).all(|s| *s == 0.0),
            "{place}: there is no 5-6"
        );
    }
}
