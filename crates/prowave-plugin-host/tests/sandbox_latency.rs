//! What a process of its own costs a block: the time the same plug-in takes to play it here
//! and there, with the blocks arriving as a sound card asks for them (so that the other
//! process has gone to sleep and must be woken). The numbers are printed
//! (`--nocapture`); the test holds the middle one below the 1 ms the sandbox may cost.

use prowave_plugin_host::{load, load_sandboxed, scan_file, Format, Instance};
use std::path::Path;
use std::time::{Duration, Instant};

const RATE: f64 = 48_000.0;
const BLOCK: usize = 128;
const BLOCKS: usize = 750;

/// How long each block took, shortest first.
fn times(instance: &Instance) -> Vec<Duration> {
    let mut processor = instance.processor();
    let period = Duration::from_secs_f64(BLOCK as f64 / RATE);
    let (mut l, mut r) = ([0.25f32; BLOCK], [0.25f32; BLOCK]);
    let mut taken: Vec<Duration> = (0..BLOCKS)
        .map(|_| {
            std::thread::sleep(period);
            let start = Instant::now();
            processor.process(&mut l, &mut r);
            start.elapsed()
        })
        .collect();
    taken.sort_unstable();
    taken
}

#[test]
fn a_sandboxed_block_costs_well_under_a_millisecond_more() {
    let Some(path) = option_env!("CLAP_FIXTURE") else {
        return;
    };
    let info = scan_file(Format::Clap, Path::new(path))
        .expect("the test plug-ins scan")
        .into_iter()
        .find(|i| !i.instrument)
        .expect("an effect");
    let here = load(&info, RATE, BLOCK).expect("load");
    let program = Path::new(env!("CARGO_BIN_EXE_prowave-plugin-host"));
    let there = load_sandboxed(&info, RATE, BLOCK, program).expect("the process starts");
    // No delay is added to the signal: the block comes back from the call that sent it.
    assert_eq!(there.latency_samples(), here.latency_samples());
    let (here, there) = (times(&here), times(&there));
    let at = |t: &[Duration], percent: usize| t[(t.len() - 1) * percent / 100];
    for (what, percent) in [("median", 50), ("95th", 95), ("99th", 99)] {
        println!(
            "{what}: {:?} in this process, {:?} in its own",
            at(&here, percent),
            at(&there, percent)
        );
    }
    let extra = at(&there, 50).saturating_sub(at(&here, 50));
    assert!(extra < Duration::from_millis(1), "{extra:?}");
}
