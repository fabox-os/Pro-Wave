//! A CLAP effect's side chain gets the signal it is given, both in this process and in a
//! process of its own. The C fixture adds its side input to its output.

use prowave_plugin_host::{load, load_sandboxed, scan_file, Format, Instance, Processor};
use std::path::Path;

mod common;

/// The effect loaded here and in its own process.
fn both() -> Vec<(&'static str, Instance)> {
    let Some(path) = common::fixture_path() else {
        return Vec::new();
    };
    let info = scan_file(Format::Clap, Path::new(path))
        .expect("the test plug-ins scan")
        .into_iter()
        .find(|i| !i.instrument)
        .expect("an effect");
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
fn the_side_input_hears_what_it_is_given_for_that_block() {
    for (place, instance) in both() {
        assert!(instance.has_side_chain(), "{place}");
        let mut processor = waiting(&instance);
        assert!(processor.has_side_chain(), "{place}");
        let key_l: Vec<f32> = (0..128).map(|i| i as f32 / 512.0).collect();
        let key_r = vec![-0.25f32; 128];
        processor.set_side_chain(&key_l, &key_r);
        let (mut l, mut r) = ([0.5f32; 128], [0.5f32; 128]);
        processor.process(&mut l, &mut r);
        for i in 0..128 {
            assert_eq!(l[i], 0.5 + key_l[i], "{place} frame {i}");
            assert_eq!(r[i], 0.25, "{place} frame {i}");
        }
        // A block it is given nothing for hears silence there, not the last signal.
        let (mut l, mut r) = ([0.5f32; 128], [0.5f32; 128]);
        processor.process(&mut l, &mut r);
        assert!(l.iter().chain(&r).all(|s| *s == 0.5), "{place}");
    }
}
