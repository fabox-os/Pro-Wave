use super::*;
use crate::testing::{level_at, render, rms, SR};

/// A B3 with no Leslie, vibrato, drive, click or percussion, the drawbars as given.
fn organ(bars: [f32; 9], changes: &[(usize, f32)]) -> Organ {
    let mut v: Vec<f32> = specs().iter().map(|p| p.default).collect();
    let clean = [
        (PERC_ON, 0.0),
        (CLICK, 0.0),
        (VIBRATO, 0.0),
        (DRIVE, 0.0),
        (LESLIE_ON, 0.0),
    ];
    for (i, x) in bars.iter().enumerate() {
        v[BAR1 + i] = *x;
    }
    for (i, x) in clean.iter().chain(changes) {
        v[*i] = *x;
    }
    Organ::new(v, SR)
}

fn only(bar: usize) -> [f32; 9] {
    let mut b = [0.0; 9];
    b[bar] = 8.0;
    b
}

fn a4(o: &mut Organ) -> Vec<f32> {
    o.note_on(69, 100);
    render(o, 24_000)
}

#[test]
fn each_drawbar_sounds_its_footage() {
    // For A4: 16' 220, 5 1/3' 659.3, 8' 440, 4' 880, 2 2/3' 1318.5, 2' 1760,
    // 1 3/5' 2217.5, 1 1/3' 2637, 1' 3520 Hz.
    let want = [
        220.0, 659.26, 440.0, 880.0, 1_318.5, 1_760.0, 2_217.5, 2_637.0, 3_520.0,
    ];
    for (bar, hz) in want.into_iter().enumerate() {
        let x = a4(&mut organ(only(bar), &[]));
        let there = level_at(&x, hz);
        assert!(there > 0.05, "drawbar {bar} at {hz}: {there}");
        assert!(
            level_at(&x, hz * 1.19) < there * 0.05,
            "drawbar {bar} alone"
        );
    }
}

#[test]
fn drawbar_positions_are_three_decibels_apart() {
    let full = rms(&a4(&mut organ(only(2), &[])));
    let mut half = only(2);
    half[2] = 6.0;
    let six = rms(&a4(&mut organ(half, &[])));
    let db = 20.0 * (full / six).log10();
    assert!((db - 6.0).abs() < 0.5, "{db}");
}

#[test]
fn the_ends_of_the_manual_fold_back() {
    assert_eq!(wheel(24, 0), wheel(36, 0), "the lowest octave of the 16'");
    assert_eq!(wheel(96, 8), wheel(84, 8), "the top of the 1'");
}

#[test]
fn percussion_sounds_once_until_every_key_is_up() {
    let third = 1_318.5;
    let mut o = organ(only(2), &[(PERC_ON, 1.0), (PERC_HARM, 1.0)]);
    o.note_on(69, 100);
    let x = render(&mut o, 4_800);
    assert!(level_at(&x, third) > 0.02, "percussion on the first key");
    render(&mut o, 48_000);
    assert!(level_at(&render(&mut o, 4_800), third) < 0.001, "it decays");
    o.note_on(72, 100);
    let y = render(&mut o, 4_800);
    assert!(
        level_at(&y, 1_567.98) < 0.001,
        "no percussion while a key is held"
    );
}

#[test]
fn the_rotors_spin_up_slowly_to_their_speeds() {
    let mut o = organ(only(2), &[(LESLIE_ON, 1.0), (ROTOR, 2.0)]);
    o.note_on(69, 100);
    render(&mut o, (SR * 0.2) as usize);
    let early = o.rotor_rates();
    render(&mut o, (SR * 10.0) as usize);
    let late = o.rotor_rates();
    assert!(
        early.0 < 6.0 && (late.0 - 6.7).abs() < 0.1,
        "{early:?} {late:?}"
    );
    assert!(early.1 < early.0, "the drum is heavier than the horn");
    assert!((late.1 - 5.8).abs() < 0.1);
    o.control(1, 0);
    o.set_param(ROTOR, 1.0);
    render(&mut o, (SR * 10.0) as usize);
    assert!((o.rotor_rates().0 - 0.83).abs() < 0.05, "chorale");
}

#[test]
fn the_leslie_changes_loudness_and_pitch_and_widens_the_sound() {
    let mut o = organ(only(3), &[(LESLIE_ON, 1.0), (ROTOR, 2.0)]);
    o.note_on(69, 100);
    render(&mut o, (SR * 4.0) as usize);
    let (l, r): (Vec<f32>, Vec<f32>) = (0..48_000).map(|_| o.render()).unzip();
    // Loudness moves with the horn...
    let blocks: Vec<f32> = l.chunks(1_200).map(rms).collect();
    let (lo, hi) = blocks
        .iter()
        .fold((f32::MAX, 0.0f32), |(a, b), v| (a.min(*v), b.max(*v)));
    assert!(hi > lo * 1.3, "{lo} {hi}");
    // ...and the two microphones hear it differently.
    let diff: Vec<f32> = l.iter().zip(&r).map(|(a, b)| a - b).collect();
    assert!(rms(&diff) > rms(&l) * 0.1);
}

#[test]
fn distortion_adds_harmonics() {
    let clean = a4(&mut organ(only(2), &[]));
    let dirty = a4(&mut organ(only(2), &[(DRIVE, 1.0)]));
    assert!(level_at(&dirty, 1_320.0) > level_at(&clean, 1_320.0) * 10.0);
}

#[test]
fn the_pedal_holds_keys_and_releases_them() {
    let mut o = organ(only(2), &[]);
    o.control(64, 127);
    o.note_on(69, 100);
    o.note_off(69);
    assert!(rms(&render(&mut o, 4_800)) > 0.03);
    o.control(64, 0);
    render(&mut o, 4_800);
    assert!(rms(&render(&mut o, 4_800)) < 1e-4);
}
