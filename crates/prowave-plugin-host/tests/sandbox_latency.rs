//! What a process of its own costs a block: the time the same plug-in takes to play it here
//! and there, with the blocks arriving as a sound card asks for them (so that the other
//! process has gone to sleep and must be woken). The numbers are printed, and in CI shown on
//! the run's page; the test holds the middle one below the 1 ms the sandbox may cost, by
//! default and in strict mode. One test, alone in its binary, so that nothing else runs beside
//! it.
#![cfg(any(unix, windows))]

use prowave_plugin_host::{load, scan_file, Format, Instance};
use std::path::Path;
use std::time::{Duration, Instant};

mod common;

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

fn at(times: &[Duration], percent: usize) -> Duration {
    times[(times.len() - 1) * percent / 100]
}

/// Measures a process of its own against `here`, and returns what the middle block costs more.
fn measure(mode: &str, here: &Instance) -> Duration {
    let there = common::load_gain()
        .expect("checked by the caller")
        .unwrap_or_else(|e| panic!("{mode}: the process starts: {e}"));
    // No delay is added to the signal: the block comes back from the call that sent it.
    assert_eq!(there.latency_samples(), here.latency_samples());
    assert!(there.restricted(), "{mode}");
    let (here, there) = (times(here), times(&there));
    let extra = at(&there, 50).saturating_sub(at(&here, 50));
    let mut report = format!("{} {mode}:", std::env::consts::OS);
    for (what, percent) in [("median", 50), ("95th", 95), ("99th", 99)] {
        report += &format!(
            " {what} {:?} in process, {:?} sandboxed;",
            at(&here, percent),
            at(&there, percent)
        );
    }
    println!("{report} extra at the median {extra:?} (limit 1 ms)");
    if std::env::var_os("GITHUB_ACTIONS").is_some() {
        println!("\n::notice title=Sandbox latency::{report} extra {extra:?}");
    }
    extra
}

#[test]
fn a_sandboxed_block_costs_well_under_a_millisecond_more() {
    let Some(path) = common::fixture_path() else {
        return;
    };
    let info = scan_file(Format::Clap, Path::new(path))
        .expect("the test plug-ins scan")
        .into_iter()
        .find(|i| !i.instrument)
        .expect("an effect");
    let here = load(&info, RATE, BLOCK).expect("load");
    let limit = Duration::from_millis(1);
    let extra = measure("default", &here);
    assert!(extra < limit, "default: {extra:?}");
    // Wine has no AppContainer to measure.
    if !common::under_wine() {
        std::env::set_var("PROWAVE_PLUGIN_SANDBOX", "strict");
        let extra = measure("strict", &here);
        assert!(extra < limit, "strict: {extra:?}");
    }
}
