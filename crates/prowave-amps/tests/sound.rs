//! Real audio through every unit, the cabinets and the example models.

use prowave_amps::{cabinet_names, unit_keys, Cabinet, NamModel, Unit};
use std::path::PathBuf;

const RATE: u32 = 48_000;

/// A second of a decaying 196 Hz string with harmonics, as a guitar's level.
fn guitar(rate: u32) -> Vec<f32> {
    (0..rate)
        .map(|i| {
            let t = i as f32 / rate as f32;
            let w = std::f32::consts::TAU * 196.0 * t;
            (w.sin() + 0.5 * (2.0 * w).sin() + 0.25 * (3.0 * w).sin()) * 0.2 * (-t).exp()
        })
        .collect()
}

fn rms(x: &[f32]) -> f32 {
    (x.iter().map(|s| s * s).sum::<f32>() / x.len() as f32).sqrt()
}

#[test]
fn every_unit_makes_finite_sound() {
    let input = guitar(RATE);
    let (mut silent, mut broken) = (Vec::new(), Vec::new());
    let keys = unit_keys();
    assert!(keys.len() > 100);
    for key in &keys {
        for rate in [44_100, RATE, 96_000] {
            let Some(mut unit) = Unit::new(key, rate) else {
                broken.push(format!("{key}: does not start at {rate}"));
                continue;
            };
            let (mut l, mut r) = (input.clone(), input.clone());
            for (l, r) in l.chunks_mut(128).zip(r.chunks_mut(128)) {
                unit.process(l, r);
            }
            if l.iter()
                .chain(&r)
                .any(|x| !x.is_finite() || x.abs() > 100.0)
            {
                broken.push(format!("{key}: bad samples at {rate}"));
            }
            if rate == RATE && rms(&l) < 1e-5 {
                silent.push(key.clone());
            }
            // Controls at both ends stay finite too.
            for end in [true, false] {
                let ends: Vec<f32> = unit
                    .controls()
                    .iter()
                    .map(|c| if end { c.max } else { c.min })
                    .collect();
                for (i, v) in ends.iter().enumerate() {
                    unit.set(i, *v);
                }
                let (mut l, mut r) = (input[..4096].to_vec(), input[..4096].to_vec());
                unit.process(&mut l, &mut r);
                if l.iter().chain(&r).any(|x| !x.is_finite()) {
                    broken.push(format!("{key}: not finite with controls at an end, {rate}"));
                }
                unit.clear();
            }
        }
    }
    println!("silent with default settings: {silent:?}");
    assert!(broken.is_empty(), "{broken:#?}");
}

#[test]
fn every_cabinet_colours_the_sound() {
    for rate in [44_100, RATE, 96_000] {
        let mut cab = Cabinet::new(rate).unwrap();
        let input = guitar(rate);
        for which in 0..cabinet_names().len() {
            cab.clear();
            let (mut l, mut r) = (input.clone(), input.clone());
            cab.process(which, &mut l, &mut r);
            assert!(l.iter().all(|x| x.is_finite()), "{which} {rate}");
            assert!(rms(&l) > 1e-3, "{which} {rate}: {}", rms(&l));
            assert_eq!(l, r);
        }
    }
}

fn model(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/models")
        .join(name)
}

#[test]
fn the_example_models_load_and_play_at_any_rate() {
    for name in [
        "lstm.nam",
        "wavenet.nam",
        "wavenet_a1_standard.nam",
        "A2.nam",
    ] {
        for rate in [44_100, RATE, 96_000] {
            let mut m =
                NamModel::load(&model(name), rate).unwrap_or_else(|e| panic!("{name}: {e}"));
            let input = guitar(rate);
            let mut x = input.clone();
            for block in x.chunks_mut(128) {
                m.process(block);
            }
            assert!(x.iter().all(|s| s.is_finite()), "{name} {rate}");
            assert!(rms(&x) > 1e-6, "{name} {rate}: {}", rms(&x));
            println!(
                "{name} at {rate}: latency {} rms {:.4} loudness {:?}",
                m.latency(),
                rms(&x),
                m.loudness()
            );
        }
    }
}

#[test]
fn a_file_that_is_no_model_is_refused() {
    let dir = std::env::temp_dir().join(format!("pw-nam-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let bad = dir.join("bad.nam");
    std::fs::write(&bad, b"{\"version\": \"0.5.0\"}").unwrap();
    assert!(NamModel::load(&bad, RATE).is_err());
    std::fs::write(&bad, b"not json at all").unwrap();
    assert!(NamModel::load(&bad, RATE).is_err());
    assert!(NamModel::load(&dir.join("missing.nam"), RATE).is_err());
    std::fs::remove_dir_all(dir).unwrap();
}

/// A model that changes nothing (one weight of 1), made for 48 kHz: what is heard is the rate
/// conversion alone, so a lost or doubled sample shows.
#[test]
fn rate_conversion_keeps_every_sample_and_reports_its_delay() {
    let dir = std::env::temp_dir().join(format!("pw-nam-id-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("identity.nam");
    std::fs::write(
        &path,
        r#"{"version":"0.5.4","architecture":"Linear","sample_rate":48000,
            "config":{"receptive_field":1,"bias":false},"weights":[1.0]}"#,
    )
    .unwrap();
    for rate in [22_050, 44_100, 48_000, 88_200, 96_000, 192_000] {
        let mut m = NamModel::load(&path, rate).unwrap();
        let late = m.latency();
        let sine = |i: usize| (std::f64::consts::TAU * 440.0 * i as f64 / f64::from(rate)).sin();
        let input: Vec<f32> = (0..rate as usize * 2)
            .map(|i| sine(i) as f32 * 0.5)
            .collect();
        let mut x = input.clone();
        let mut at = 0;
        for size in [1usize, 7, 128, 512, 1000, 33].iter().cycle() {
            let end = (at + size).min(x.len());
            m.process(&mut x[at..end]);
            at = end;
            if at == x.len() {
                break;
            }
        }
        let worst = (4_000..x.len())
            .map(|i| (x[i] - input[i - late]).abs())
            .fold(0.0, f32::max);
        println!("identity at {rate}: latency {late}, worst error {worst}");
        assert!(worst < 0.01, "{rate}: {worst}");
    }
    std::fs::remove_dir_all(dir).unwrap();
}
