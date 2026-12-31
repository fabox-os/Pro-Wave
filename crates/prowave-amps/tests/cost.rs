//! Prints what each kind of effect costs; run with `--ignored --nocapture` in release.

use prowave_amps::{Cabinet, NamModel, Unit};
use std::path::PathBuf;
use std::time::Instant;

fn resident_kb() -> usize {
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|s| {
            s.lines()
                .find_map(|l| l.strip_prefix("VmRSS:"))
                .and_then(|v| v.split_whitespace().next()?.parse().ok())
        })
        .unwrap_or(0)
}

/// Percent of one core for stereo 48 kHz.
fn load(mut block: impl FnMut(&mut [f32], &mut [f32])) -> f64 {
    let seed: Vec<f32> = (0..128).map(|i| (i as f32 * 0.03).sin() * 0.2).collect();
    let blocks = 48_000 * 10 / 128;
    let start = Instant::now();
    for _ in 0..blocks {
        let (mut l, mut r) = (seed.clone(), seed.clone());
        block(&mut l, &mut r);
        std::hint::black_box((&l, &r));
    }
    start.elapsed().as_secs_f64() / 10.0 * 100.0
}

#[test]
#[ignore]
fn print_costs() {
    for key in [
        "gxamp",
        "gxamp3",
        "tonestack_twin",
        "freeverb",
        "delay",
        "fuzzface",
    ] {
        let before = resident_kb();
        let mut u = Unit::new(key, 48_000).unwrap();
        let cpu = load(|l, r| u.process(l, r));
        println!("{key}: {cpu:.2}% CPU, +{} KB", resident_kb() - before);
    }
    let before = resident_kb();
    let mut cab = Cabinet::new(48_000).unwrap();
    let cpu = load(|l, r| cab.process(0, l, r));
    println!(
        "cabinet 4x12: {cpu:.2}% CPU, +{} KB",
        resident_kb() - before
    );
    for name in [
        "wavenet.nam",
        "wavenet_a1_standard.nam",
        "A2.nam",
        "lstm.nam",
    ] {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/models")
            .join(name);
        let before = resident_kb();
        let mut m = NamModel::load(&path, 48_000).unwrap();
        let cpu = load(|l, _| m.process(l));
        println!(
            "{name}: {cpu:.2}% CPU, +{} KB",
            resident_kb().saturating_sub(before)
        );
    }
}
