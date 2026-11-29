//! Tideway against the original C++ stretcher it is ported from: every line of
//! `golden/cases.txt` is run through both, and the results must agree to within rounding. The
//! expected results were made by running the original program on the inputs
//! `golden/make_inputs.py` writes, when the port was made.
//!
//! The two use different FFTs (the original's pffft, realfft here), so the samples are not
//! identical: the error is measured as the RMS of the difference over the RMS of the original.
//! On the system the files were made on it is under -55 dB (mostly -70 to -105 dB); other
//! systems' maths libraries add a little more.

use prowave_stretch::{tideway_stretch, TidewaySettings};
use std::path::PathBuf;

fn dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden")
}

fn read_f32(name: &str) -> Vec<f32> {
    let path = dir().join(format!("{name}.f32"));
    let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let (chunks, _) = bytes.as_chunks::<4>();
    chunks.iter().map(|c| f32::from_le_bytes(*c)).collect()
}

/// The most error allowed, in dB under the original's level.
fn limit_db() -> f64 {
    if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        -50.0
    } else {
        -35.0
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
        let (name, input, ch) = (w[0], w[1], w[2].parse::<usize>().expect("channels"));
        let settings = TidewaySettings {
            time_ratio: w[3].parse().expect("time"),
            pitch_ratio: w[4].parse().expect("pitch"),
            keep_formants: w[5] == "1",
        };
        let want = read_f32(name);
        let got = tideway_stretch(&read_f32(input), ch, 44_100, settings);
        assert_eq!(got.len(), want.len(), "{name}: length");
        let diff: f64 = got
            .iter()
            .zip(&want)
            .map(|(a, b)| f64::from(a - b).powi(2))
            .sum();
        let level: f64 = want.iter().map(|b| f64::from(*b).powi(2)).sum();
        let db = 10.0 * (diff.max(1e-30) / level.max(1e-30)).log10();
        println!("{name:18} {db:7.1} dB");
        if db > limit_db() {
            failures.push(format!("{name}: {db:.1} dB"));
        }
        count += 1;
    }
    assert!(count >= 10, "only {count} cases");
    assert!(
        failures.is_empty(),
        "differs from the original: {failures:?}"
    );
}

#[test]
fn passes_through_untouched_at_no_change() {
    let input = read_f32("in_voice_2");
    let out = tideway_stretch(&input, 2, 44_100, TidewaySettings::default());
    assert_eq!(out, input);
}
