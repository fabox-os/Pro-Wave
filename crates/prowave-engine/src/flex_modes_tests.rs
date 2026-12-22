use super::*;

const SR: u32 = 44_100;

fn sine(hz: f64, seconds: f64) -> Vec<f32> {
    let n = (seconds * f64::from(SR)) as usize;
    (0..n)
        .flat_map(|i| {
            let s = (std::f64::consts::TAU * hz * i as f64 / f64::from(SR)).sin() as f32 * 0.5;
            [s, s]
        })
        .collect()
}

/// Bursts of a sine of 500 Hz at `times`, 100 ms long, decaying.
fn hits(times: &[f64], seconds: f64) -> Vec<f32> {
    let n = (seconds * f64::from(SR)) as usize;
    let mut v = vec![0.0f32; n * 2];
    for t in times {
        let a = (t * f64::from(SR)) as usize;
        for k in 0..4410 {
            if a + k < n {
                let s = (std::f64::consts::TAU * 500.0 * k as f64 / f64::from(SR)).sin() as f32
                    * 0.8
                    * (1.0 - k as f32 / 4410.0);
                v[2 * (a + k)] = s;
                v[2 * (a + k) + 1] = s;
            }
        }
    }
    v
}

fn rms(x: &[f32], from: f64, to: f64) -> f64 {
    let (a, b) = (
        (from * f64::from(SR)) as usize,
        (to * f64::from(SR)) as usize,
    );
    let n = (b - a) as f64;
    ((a..b)
        .map(|i| f64::from(x[2 * i]) * f64::from(x[2 * i]))
        .sum::<f64>()
        / n)
        .sqrt()
}

fn pt(src: f64, dst: f64) -> WarpPoint {
    WarpPoint { src, dst }
}

#[test]
fn slicing_moves_each_transient_without_stretching_it() {
    let input = hits(&[0.5, 1.0, 1.5], 2.0);
    let params = FlexParams {
        fill_gaps: false,
        ..FlexParams::default()
    };
    // One marker on the second hit pulls it 0.2 s later; the third stays where it is.
    let out = warp_with(
        &input,
        SR,
        &[pt(0.5, 0.5), pt(1.0, 1.2), pt(1.5, 1.5)],
        &[0.5, 1.0, 1.5],
        FlexMode::Slicing,
        params,
    );
    // Nothing where the second hit was; the hit is whole at its new place.
    assert!(rms(&out, 1.01, 1.09) < 1e-3, "{}", rms(&out, 1.01, 1.09));
    assert!(rms(&out, 1.205, 1.25) > 0.2);
    assert!(rms(&out, 1.505, 1.55) > 0.2);
    assert!(rms(&out, 0.505, 0.55) > 0.2);
}

#[test]
fn slicing_fills_gaps_and_shortens_slices() {
    let input = sine(440.0, 1.0);
    let markers = [pt(0.5, 1.0)];
    let gap = |p: FlexParams| {
        let out = warp_with(&input, SR, &markers, &[0.5], FlexMode::Slicing, p);
        (rms(&out, 0.7, 0.9), out)
    };
    let base = FlexParams::default();
    let (filled, _) = gap(base);
    assert!(
        filled > 0.3,
        "the gap repeats the end of the slice: {filled}"
    );
    let (empty, _) = gap(FlexParams {
        fill_gaps: false,
        ..base
    });
    assert!(empty < 1e-4, "{empty}");
    let (faded, out) = gap(FlexParams { decay: 1.0, ..base });
    assert!(faded < filled * 0.6, "{faded} vs {filled}");
    assert!(rms(&out, 0.97, 0.99) < 0.05);
    // Half the slice length: each slice stops half way.
    let (_, out) = gap(FlexParams {
        slice_length: 0.5,
        ..base
    });
    assert!(rms(&out, 0.3, 0.45) < 1e-4);
    assert!(rms(&out, 0.1, 0.2) > 0.3);
    assert!(FlexParams {
        slice_length: 0.5,
        ..base
    }
    .changes_sound(FlexMode::Slicing));
    assert!(!base.changes_sound(FlexMode::Slicing));
}

#[test]
fn rhythmic_keeps_the_pitch_by_looping_and_leaves_attacks_alone() {
    let input = sine(440.0, 1.0);
    let out = warp_with(
        &input,
        SR,
        &[pt(0.999, 2.0)],
        &[],
        FlexMode::Rhythmic,
        FlexParams::default(),
    );
    assert!((out.len() as f64 / 2.0 / f64::from(SR) - 2.0).abs() < 0.01);
    // The looped half is at the same pitch and level, with no jumps.
    let mono: Vec<f32> = out.chunks(2).map(|c| c[0]).collect();
    let track = flex::pitch_track(&mono[SR as usize + 4410..], SR);
    let found: Vec<f32> = track.iter().flatten().copied().collect();
    assert!(!found.is_empty() && found.iter().all(|hz| (hz - 440.0).abs() < 8.0));
    assert!(rms(&out, 1.2, 1.9) > 0.3);
    let step = mono
        .windows(2)
        .fold(0.0f32, |m, w| m.max((w[1] - w[0]).abs()));
    assert!(step < 0.06, "no click where the loop wraps: {step}");
    // The part before the loop is the recording itself.
    assert!(out[..SR as usize]
        .iter()
        .zip(&input[..SR as usize])
        .all(|(a, b)| (a - b).abs() < 1e-6));
}

#[test]
fn rhythmic_decay_fades_the_loop_and_a_shorter_piece_is_cut() {
    let input = sine(440.0, 1.0);
    let params = FlexParams {
        decay: 1.0,
        ..FlexParams::default()
    };
    let out = warp_with(
        &input,
        SR,
        &[pt(0.999, 2.0)],
        &[],
        FlexMode::Rhythmic,
        params,
    );
    assert!(rms(&out, 1.9, 1.98) < rms(&out, 0.9, 0.98) * 0.3);
    let short = warp_with(
        &input,
        SR,
        &[pt(0.999, 0.5)],
        &[],
        FlexMode::Rhythmic,
        FlexParams::default(),
    );
    assert!(short[..SR as usize / 4]
        .iter()
        .zip(&input[..SR as usize / 4])
        .all(|(a, b)| (a - b).abs() < 1e-6));
}

#[test]
fn tempophone_grains_keep_the_pitch_and_follow_the_grain_size() {
    let input = sine(440.0, 1.0);
    let run = |grain: f32| {
        warp_with(
            &input,
            SR,
            &[pt(0.999, 2.0)],
            &[],
            FlexMode::Tempophone,
            FlexParams {
                grain,
                ..FlexParams::default()
            },
        )
    };
    let (small, big) = (run(0.02), run(0.12));
    assert_eq!(small.len(), big.len());
    assert_ne!(small, big, "the grain size is heard");
    let mono: Vec<f32> = big.chunks(2).map(|c| c[0]).collect();
    let found: Vec<f32> = flex::pitch_track(&mono, SR)
        .iter()
        .flatten()
        .copied()
        .collect();
    let mut sorted = found.clone();
    sorted.sort_by(f32::total_cmp);
    assert!((sorted[sorted.len() / 2] - 440.0).abs() < 10.0);
}

#[test]
fn monophonic_percussive_puts_every_transient_exactly_on_the_map() {
    let input = hits(&[0.5, 1.0, 1.5], 2.0);
    let start = |percussive: bool| {
        let out = warp_with(
            &input,
            SR,
            &[pt(1.9, 2.85)],
            &[0.5, 1.0, 1.5],
            FlexMode::Monophonic,
            FlexParams {
                percussive,
                ..FlexParams::default()
            },
        );
        // Where the third hit starts, at 1.5 times its old place.
        (2 * SR as usize..3 * SR as usize)
            .find(|i| out[2 * i].abs() > 0.3)
            .map(|i| i as f64 / f64::from(SR))
            .unwrap()
    };
    assert!((start(true) - 2.25).abs() < 0.005, "{}", start(true));
}

#[test]
fn nothing_moved_is_the_recording_itself() {
    let input = sine(330.0, 1.0);
    for mode in [FlexMode::Slicing, FlexMode::Rhythmic] {
        let out = warp_with(
            &input,
            SR,
            &[],
            &[0.25, 0.5, 0.75],
            mode,
            FlexParams::default(),
        );
        assert_eq!(out.len(), input.len(), "{mode:?}");
        assert!(
            out.iter().zip(&input).all(|(a, b)| (a - b).abs() < 1e-6),
            "{mode:?}: no dip at the transients"
        );
    }
}

#[test]
fn markers_win_over_transients_and_wild_values_are_tamed() {
    let map = map_with_transients(&[pt(1.0, 1.5)], &[0.999, 1.001, 0.5, f64::NAN, 9.0], 2.0);
    assert_eq!(
        map.iter().map(|p| p.src).collect::<Vec<_>>(),
        [0.0, 0.5, 1.0]
    );
    assert_eq!(map[1].dst, 0.75);
    let wild = FlexParams {
        decay: f32::NAN,
        slice_length: -1.0,
        loop_length: 1e9,
        loop_offset: -5.0,
        grain: f32::INFINITY,
        grain_crossfade: 7.0,
        ..FlexParams::default()
    };
    let input = sine(100.0, 0.2);
    for mode in FlexMode::ALL {
        let _ = warp_with(&input, SR, &[pt(0.1, 0.4)], &[0.05], mode, wild);
        let _ = warp_with(&[], SR, &[], &[1.0], mode, wild);
        let _ = warp_with(&input, 0, &[pt(0.1, 1e12)], &[0.001], mode, wild);
    }
}
