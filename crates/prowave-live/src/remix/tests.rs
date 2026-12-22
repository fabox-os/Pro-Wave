use super::*;

const RATE: f32 = 48_000.0;
/// 120 BPM.
const PER_BEAT: f64 = 24_000.0;

fn sine(hz: f32, i: usize) -> f32 {
    (i as f32 * hz * std::f32::consts::TAU / RATE).sin()
}

/// Runs `input` through from frame `from`, one value per frame on both sides.
fn run(p: &mut RemixProcessor, from: usize, len: usize, input: impl Fn(usize) -> f32) -> Vec<f32> {
    (from..from + len)
        .map(|i| {
            let v = input(i);
            p.process(i as f64 / PER_BEAT, PER_BEAT, [v, v])[0]
        })
        .collect()
}

fn rms(v: &[f32]) -> f32 {
    (v.iter().map(|s| s * s).sum::<f32>() / v.len().max(1) as f32).sqrt()
}

fn pad(x: f32, y: f32) -> Pad {
    Pad { on: true, x, y }
}

#[test]
fn nothing_held_changes_nothing() {
    let mut p = RemixProcessor::new(RATE);
    let out = run(&mut p, 0, 4800, |i| sine(440.0, i));
    assert!(out.iter().enumerate().all(|(i, v)| *v == sine(440.0, i)));
}

#[test]
fn the_gate_opens_and_closes_on_the_beat() {
    let mut p = RemixProcessor::new(RATE);
    // The left of the pad: one beat to a cycle, full depth.
    p.set(Remix {
        gate: pad(0.0, 1.0),
        ..Remix::default()
    });
    let out = run(&mut p, 0, 48_000, |_| 0.5);
    assert!((rms(&out[100..11_900]) - 0.5).abs() < 1e-3, "open");
    assert!(rms(&out[12_100..23_900]) < 1e-3, "closed");
    assert!((rms(&out[24_100..35_900]) - 0.5).abs() < 1e-3, "open again");
}

#[test]
fn the_filter_takes_the_highs_to_the_left_and_the_lows_to_the_right() {
    let level = |x: f32, hz: f32| {
        let mut p = RemixProcessor::new(RATE);
        p.set(Remix {
            filter: pad(x, 0.0),
            ..Remix::default()
        });
        rms(&run(&mut p, 0, 48_000, |i| sine(hz, i))[24_000..])
    };
    let full = std::f32::consts::FRAC_1_SQRT_2;
    assert!(level(0.1, 8_000.0) < 0.1 * full);
    assert!(level(0.1, 50.0) > 0.7 * full);
    assert!(level(0.9, 50.0) < 0.1 * full);
    assert!(level(0.9, 12_000.0) > 0.7 * full);
    assert!(
        (level(0.5, 8_000.0) - full).abs() < 0.01,
        "the middle is off"
    );
}

#[test]
fn repeater_loops_the_last_slice_and_reverse_plays_it_backwards() {
    let ramp = |i: usize| i as f32 / 100_000.0;
    let mut p = RemixProcessor::new(RATE);
    run(&mut p, 0, 30_000, ramp);
    // The third step is a quarter of a beat: 6000 frames.
    p.set(Remix {
        repeater: pad(0.6, 1.0),
        ..Remix::default()
    });
    let out = run(&mut p, 30_000, 18_000, ramp);
    // Past the 3 ms fade: the slice from frame 24000 on, again and again.
    for pass in 0..3 {
        let at = pass * 6000 + 1000;
        assert!((out[at] - ramp(25_000)).abs() < 1e-5, "{pass}: {}", out[at]);
    }
    p.set(Remix::default());
    let back = run(&mut p, 48_000, 1000, ramp);
    assert!((back[999] - ramp(48_999)).abs() < 1e-5, "released");
    let mut p = RemixProcessor::new(RATE);
    run(&mut p, 0, 30_000, ramp);
    p.set(Remix {
        reverse: pad(0.9, 1.0),
        ..Remix::default()
    });
    let out = run(&mut p, 30_000, 6000, ramp);
    assert!((out[1000] - ramp(28_999)).abs() < 1e-5, "{}", out[1000]);
    assert!(out[2000] < out[1000], "going down");
}

#[test]
fn wild_pad_values_are_tamed() {
    let mut p = RemixProcessor::new(RATE);
    let wild = Pad {
        on: true,
        x: f32::NAN,
        y: f32::INFINITY,
    };
    p.set(Remix {
        gate: wild,
        filter: wild,
        repeater: wild,
        reverse: wild,
    });
    assert!(run(&mut p, 0, 4800, |i| sine(440.0, i))
        .iter()
        .all(|v| v.is_finite() && v.abs() <= 2.0));
}
