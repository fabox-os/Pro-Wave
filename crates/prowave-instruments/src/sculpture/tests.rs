use super::*;
use crate::testing::{brightness, level_at, peak_hz, render, rms, SR};

fn sculpture(changes: &[(usize, f32)]) -> Sculpture {
    let mut v: Vec<f32> = specs().iter().map(|p| p.default).collect();
    let clean = [(TENSION, 0.0), (BODY_MID, 0.0), (SPREAD, 0.0)];
    for (i, x) in clean.iter().chain(changes) {
        v[*i] = *x;
    }
    Sculpture::new(v, SR)
}

fn play(changes: &[(usize, f32)], note: u8, frames: usize) -> Vec<f32> {
    let mut s = sculpture(changes);
    s.note_on(note, 100);
    render(&mut s, frames)
}

#[test]
fn the_string_sounds_at_its_pitch_with_every_exciter() {
    for exciter in 0..4 {
        let x = play(&[(EXCITER, exciter as f32)], 57, 48_000);
        let found = peak_hz(&x[12_000..], 180.0, 270.0);
        assert!((found - 220.0).abs() < 4.0, "exciter {exciter}: {found}");
        assert!(rms(&x) > 0.01, "exciter {exciter}: {}", rms(&x));
    }
}

#[test]
fn a_bow_and_breath_hold_the_note_while_a_pick_dies_away() {
    let late = |x: Vec<f32>| rms(&x[144_000..]) / rms(&x[..24_000]).max(1e-9);
    let pick = late(play(&[(EXCITER, 0.0)], 57, 168_000));
    let bow = late(play(&[(EXCITER, 2.0)], 57, 168_000));
    let blow = late(play(&[(EXCITER, 3.0)], 57, 168_000));
    assert!(pick < 0.4, "{pick}");
    assert!(bow > 0.6, "{bow}");
    assert!(blow > 0.5, "{blow}");
}

#[test]
fn the_materials_ring_and_stretch_differently() {
    let ring = |x: f32, y: f32| {
        let v = play(&[(MATERIAL_X, x), (MATERIAL_Y, y)], 57, 96_000);
        rms(&v[72_000..]) / rms(&v[..12_000]).max(1e-9)
    };
    let (steel, wood) = (ring(1.0, 0.0), ring(0.0, 1.0));
    assert!(steel > wood * 5.0, "steel {steel} wood {wood}");
    // Glass is stiff: its 8th partial is well above 8 times the fundamental.
    let glass = play(
        &[(MATERIAL_X, 1.0), (MATERIAL_Y, 1.0), (EXCITER, 1.0)],
        45,
        24_000,
    );
    let (_, _, b) = material(1.0, 1.0);
    let stretched = 8.0 * 110.0 * ((1.0 + b * 64.0) / (1.0 + b)).sqrt();
    assert!(stretched > 950.0);
    assert!(level_at(&glass, stretched) > level_at(&glass, 880.0) * 2.0);
}

#[test]
fn the_excitation_point_removes_the_harmonics_with_a_node_there() {
    // Struck in the middle, the even harmonics are not set moving.
    let x = play(&[(EXCITER, 1.0), (EXCITE_POS, 0.5)], 45, 24_000);
    assert!(level_at(&x, 220.0) < level_at(&x, 330.0) * 0.1);
}

#[test]
fn a_damper_shortens_and_an_obstacle_buzzes() {
    let open = play(&[], 45, 48_000);
    let damped = play(&[(DISTURBER, 1.0), (DISTURB_AMOUNT, 1.0)], 45, 48_000);
    assert!(rms(&damped[24_000..]) < rms(&open[24_000..]) * 0.4);
    let buzz = play(&[(DISTURBER, 2.0), (DISTURB_AMOUNT, 1.0)], 45, 12_000);
    assert!(brightness(&buzz, 2_000.0) > brightness(&open[..12_000], 2_000.0) * 1.3);
}

#[test]
fn releasing_damps_the_string() {
    let mut s = sculpture(&[(RELEASE, 0.1), (MATERIAL_X, 1.0)]);
    s.note_on(57, 100);
    render(&mut s, 9_600);
    s.note_off(57);
    render(&mut s, 14_400);
    assert!(rms(&render(&mut s, 4_800)) < 1e-3);
}
