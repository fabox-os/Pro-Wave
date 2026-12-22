use super::*;
use crate::testing::{brightness, level_at, peak_hz, render, rms, SR};

fn es2(changes: &[(usize, f32)]) -> Es2 {
    let mut v: Vec<f32> = specs().iter().map(|p| p.default).collect();
    // One plain saw, no modulation, so tests measure one thing at a time.
    let clean = [
        (LEVEL2, 0.0),
        (LEVEL3, 0.0),
        (ENV_TO_CUTOFF, 0.0),
        (CUTOFF1, 20_000.0),
        (RESO1, 0.0),
        (ROUTER_FIRST, 0.0),
        (ROUTER_FIRST + 1, 0.0),
        (ROUTER_FIRST + SLOT_FIELDS, 0.0),
        (ROUTER_FIRST + SLOT_FIELDS + 1, 0.0),
    ];
    for (i, x) in clean.iter().chain(changes) {
        v[*i] = *x;
    }
    Es2::new(v, SR)
}

fn play(inst: &mut Es2, pitch: u8, frames: usize) -> Vec<f32> {
    inst.note_on(pitch, 100);
    render(inst, frames)
}

#[test]
fn a_note_sounds_at_its_pitch_and_the_tuning_moves_it() {
    let x = play(&mut es2(&[]), 69, 24_000);
    assert!((peak_hz(&x, 300.0, 600.0) - 440.0).abs() < 2.0);
    let mut high = es2(&[]);
    high.clock(&Clock {
        tuning_hz: 453.0,
        ..Clock::default()
    });
    let y = play(&mut high, 69, 24_000);
    assert!((peak_hz(&y, 300.0, 600.0) - 453.0).abs() < 2.0);
}

#[test]
fn the_cutoff_darkens_the_sound() {
    let open = play(&mut es2(&[]), 45, 9_600);
    let dark = play(&mut es2(&[(CUTOFF1, 250.0)]), 45, 9_600);
    assert!(brightness(&dark, 2_000.0) < brightness(&open, 2_000.0) * 0.2);
}

#[test]
fn fm_adds_partials_to_the_sine() {
    let plain = play(&mut es2(&[(WAVE1, 2.0)]), 69, 24_000);
    let fm = play(
        &mut es2(&[(WAVE1, 2.0), (WAVE2, 2.0), (FM, 0.8)]),
        69,
        24_000,
    );
    let upper = |x: &[f32]| -> f32 { (2..8).map(|h| level_at(x, 440.0 * h as f32)).sum() };
    assert!(upper(&plain) < 4e-3, "{}", upper(&plain));
    assert!(upper(&fm) > 0.02, "{}", upper(&fm));
}

#[test]
fn distortion_adds_harmonics_to_a_sine() {
    let plain = play(&mut es2(&[(WAVE1, 2.0)]), 57, 24_000);
    let hard = play(
        &mut es2(&[(WAVE1, 2.0), (DIST, 2.0), (DIST_AMOUNT, 1.0)]),
        57,
        24_000,
    );
    assert!(level_at(&hard, 660.0) > level_at(&plain, 660.0) * 20.0);
}

#[test]
fn a_router_slot_moves_the_pitch_and_the_bend_wheel_does_too() {
    // Constant to Pitch 1 at 0.71 of the slot: an octave up.
    let mut up = es2(&[
        (ROUTER_FIRST, 13.0),
        (ROUTER_FIRST + 1, 1.0),
        (ROUTER_FIRST + 2, 0.7072),
    ]);
    let x = play(&mut up, 57, 24_000);
    assert!(
        (peak_hz(&x, 300.0, 1_200.0) - 440.0).abs() < 4.0,
        "12 st up"
    );
    let mut bent = es2(&[(BEND_RANGE, 12.0)]);
    bent.note_on(57, 100);
    bent.control(crate::PITCH_BEND, 16_383);
    let y = render(&mut bent, 24_000);
    assert!((peak_hz(&y, 300.0, 600.0) - 440.0).abs() < 3.0);
}

#[test]
fn the_vector_envelope_moves_the_mix_between_the_oscillators() {
    // Oscillator 2 an octave up: the vector moves from oscillator 1 to 2.
    let mut v: Vec<(usize, f32)> = vec![
        (WAVE1, 2.0),
        (WAVE2, 2.0),
        (WAVE3, 2.0),
        (SEMI2, 12.0),
        (SEMI3, 0.0),
        (FINE2, 0.0),
        (FINE3, 0.0),
        (LEVEL1, 0.8),
        (LEVEL2, 0.8),
        (LEVEL3, 0.0),
        (SUSTAIN3, 1.0),
        (VECTOR_ON, 1.0),
        (VECTOR_MIX, 1.0),
        (VECTOR_SUSTAIN, 2.0),
    ];
    let points = [(0.0, 0.0, 1.0), (1.0, -1.0, -1.0)];
    for (i, (t, x, y)) in points.into_iter().enumerate() {
        let at = VECTOR_FIRST + i * POINT_FIELDS;
        v.extend([(at, t), (at + 1, x), (at + 2, y)]);
    }
    let mut inst = es2(&v);
    let x = play(&mut inst, 57, 96_000);
    let early = &x[2_400..12_000];
    let late = &x[72_000..96_000];
    assert!(level_at(early, 220.0) > level_at(early, 440.0) * 3.0);
    assert!(level_at(late, 440.0) > level_at(late, 220.0) * 3.0);
}

#[test]
fn the_release_fades_and_the_pedal_holds() {
    let mut a = es2(&[(RELEASE3, 0.05)]);
    a.note_on(60, 100);
    render(&mut a, 9_600);
    a.note_off(60);
    assert!(rms(&render(&mut a, 24_000)[9_600..]) < 1e-3);
    let mut b = es2(&[(RELEASE3, 0.05)]);
    b.control(64, 127);
    b.note_on(60, 100);
    render(&mut b, 4_800);
    b.note_off(60);
    assert!(rms(&render(&mut b, 9_600)) > 0.05);
    b.control(64, 0);
    render(&mut b, 14_400);
    assert!(rms(&render(&mut b, 4_800)) < 1e-3);
}

#[test]
fn mono_mode_returns_to_the_held_note() {
    let mut inst = es2(&[(VOICE_MODE, 2.0)]);
    inst.note_on(57, 100);
    inst.note_on(69, 100);
    let x = render(&mut inst, 24_000);
    assert!((peak_hz(&x, 150.0, 600.0) - 440.0).abs() < 3.0);
    inst.note_off(69);
    let y = render(&mut inst, 24_000);
    assert!((peak_hz(&y, 150.0, 600.0) - 220.0).abs() < 2.0);
}
