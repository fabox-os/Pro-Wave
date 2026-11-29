//! Vortex Pulse against the program it is ported from: every line of
//! `vortex_pulse_golden/cases.txt` is run through the effect, and the result must agree with
//! the original's to within rounding. The expected results were made by running the original
//! on the inputs `vortex_pulse_golden/make_inputs.py` writes, when the port was made: the
//! original was first run on 8 s of silence, so it started idle, as the effect does.
//!
//! Pot moves in a case (`block:param:value`) happen at that block boundary of the case's block
//! size, as in the original, which reads its controls once a block. A mono signal goes to both
//! channels, and the left channel is compared. The error is the RMS of the difference over the
//! RMS of the original.

use prowave_engine::{Fx, FxKind};
use std::path::PathBuf;

fn dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/vortex_pulse_golden")
}

fn read_f32(name: &str) -> Vec<f32> {
    let path = dir().join(format!("{name}.f32"));
    let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let (chunks, _) = bytes.as_chunks::<4>();
    chunks.iter().map(|c| f32::from_le_bytes(*c)).collect()
}

/// The most error allowed, in dB under the original's level. The maths library of another
/// system rounds `pow` and `tan` a little differently.
fn limit_db() -> f64 {
    if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        -120.0
    } else {
        -90.0
    }
}

#[test]
fn matches_the_original() {
    let cases = std::fs::read_to_string(dir().join("cases.txt")).expect("cases.txt");
    let mut failures = Vec::new();
    let mut count = 0;
    for line in cases.lines() {
        let w: Vec<&str> = line.split_whitespace().collect();
        if w.is_empty() || w[0].starts_with('#') {
            continue;
        }
        let (name, input) = (w[0], w[1]);
        let rate: f32 = w[2].parse().expect("rate");
        let block: usize = w[3].parse().expect("block");
        let mut params = FxKind::VortexPulse.defaults();
        // Level, Tone, Attack, Sustain, VCA: the columns after the block size.
        for (k, v) in w[4..9].iter().enumerate() {
            params[k] = v.parse().expect("parameter");
        }
        let moves: Vec<(usize, usize, f32)> = w[9..]
            .iter()
            .map(|m| {
                let p: Vec<&str> = m.split(':').collect();
                (
                    p[0].parse().expect("block"),
                    p[1].parse().expect("param"),
                    p[2].parse().expect("value"),
                )
            })
            .collect();
        let mut fx = Fx::new(FxKind::VortexPulse, params, false, rate);
        let signal = read_f32(input);
        let want = read_f32(name);
        let mut got = Vec::with_capacity(signal.len());
        for (b, chunk) in signal.chunks(block).enumerate() {
            for &(at, param, value) in &moves {
                if at == b {
                    fx.set_param(param, value);
                }
            }
            for &x in chunk {
                got.push(fx.process(x, x).0);
            }
        }
        assert_eq!(got.len(), want.len(), "{name}: length");
        let diff: f64 = got
            .iter()
            .zip(&want)
            .map(|(a, b)| f64::from(a - b).powi(2))
            .sum();
        let level: f64 = want.iter().map(|b| f64::from(*b).powi(2)).sum();
        let db = 10.0 * (diff.max(1e-40) / level.max(1e-40)).log10();
        println!("{name:16} {db:8.1} dB");
        if db > limit_db() {
            failures.push(format!("{name}: {db:.1} dB"));
        }
        count += 1;
    }
    assert!(count >= 12, "only {count} cases");
    assert!(
        failures.is_empty(),
        "differs from the original: {failures:?}"
    );
}
