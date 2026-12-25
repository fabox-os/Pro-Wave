use super::*;
use crate::testing::{brightness, level_at, peak_hz, render, rms, SR};

fn retro(changes: &[(usize, f32)]) -> Retro {
    let mut v: Vec<f32> = specs().iter().map(|p| p.default).collect();
    let clean = [
        (CUTOFF, 20_000.0),
        (FILTER_ENV, 0.0),
        (KEY_TRACK, 0.0),
        (RESO, 0.0),
        (CHORUS, 0.0),
        (DETUNE, 0.0),
        (WT_DETUNE, 0.0),
        (A_SUSTAIN, 1.0),
    ];
    for (i, x) in clean.iter().chain(changes) {
        v[*i] = *x;
    }
    Retro::new(v, SR)
}

fn play(changes: &[(usize, f32)], pitch: u8, frames: usize) -> Vec<f32> {
    let mut r = retro(changes);
    r.note_on(pitch, 100);
    render(&mut r, frames)
}

#[test]
fn every_engine_plays_the_note() {
    for engine in 0..4 {
        let x = play(&[(ENGINE, engine as f32), (SYNC_ENV, 0.0)], 57, 24_000);
        let found = peak_hz(&x, 200.0, 240.0);
        assert!((found - 220.0).abs() < 2.0, "engine {engine}: {found}");
        assert!(rms(&x) > 0.02, "engine {engine}");
    }
}

#[test]
fn the_engines_sound_different() {
    let spectra: Vec<Vec<f32>> = (0..4)
        .map(|e| {
            let x = play(&[(ENGINE, e as f32), (SYNC_ENV, 0.0)], 57, 24_000);
            (1..8).map(|h| level_at(&x, 220.0 * h as f32)).collect()
        })
        .collect();
    for a in 0..4 {
        for b in a + 1..4 {
            let diff: f32 = spectra[a]
                .iter()
                .zip(&spectra[b])
                .map(|(x, y)| (x - y).abs())
                .sum();
            assert!(diff > 0.02, "engines {a} and {b}: {diff}");
        }
    }
}

#[test]
fn hard_sync_keeps_the_pitch_of_the_master_while_the_slave_moves() {
    let changes = [(ENGINE, 1.0), (SYNC_ENV, 0.0), (SYNC_AMOUNT, 0.5)];
    let x = play(&changes, 45, 48_000);
    // The period stays that of the 110 Hz master...
    let period = (SR / 110.0).round() as usize;
    let diff: Vec<f32> = x[4_800..9_600]
        .iter()
        .zip(&x[4_800 + period..])
        .map(|(a, b)| a - b)
        .collect();
    assert!(rms(&diff) < rms(&x[4_800..9_600]) * 0.25);
    // ...while the slave brightens it.
    let low = play(
        &[(ENGINE, 1.0), (SYNC_ENV, 0.0), (SYNC_AMOUNT, 0.0)],
        45,
        9_600,
    );
    assert!(brightness(&x[..9_600], 500.0) > brightness(&low, 500.0));
}

#[test]
fn the_wavetable_position_and_the_fm_amount_change_the_spectrum() {
    let sine_like = play(&[(ENGINE, 2.0), (POSITION, 0.0), (POS_ENV, 0.0)], 57, 9_600);
    let saw_like = play(
        &[(ENGINE, 2.0), (POSITION, 0.66), (POS_ENV, 0.0)],
        57,
        9_600,
    );
    assert!(brightness(&saw_like, 1_000.0) > brightness(&sine_like, 1_000.0) * 5.0);
    let pure = play(
        &[(ENGINE, 3.0), (FM_AMOUNT, 0.0), (FM_ENV, 0.0)],
        57,
        24_000,
    );
    let rich = play(
        &[(ENGINE, 3.0), (FM_AMOUNT, 6.0), (FM_ENV, 0.0)],
        57,
        24_000,
    );
    assert!(level_at(&pure, 660.0) < 1e-3);
    assert!(level_at(&rich, 660.0) > 0.01);
}

#[test]
fn a_high_wavetable_note_has_nothing_folded_back() {
    // A note at 2 kHz has harmonics to 24 kHz only: nothing below the fundamental.
    let x = play(
        &[(ENGINE, 2.0), (POSITION, 1.0), (POS_ENV, 0.0)],
        96,
        24_000,
    );
    let f0 = level_at(&x, 2_093.0);
    for hz in [500.0, 1_100.0, 1_700.0] {
        assert!(level_at(&x, hz) < f0 * 0.01, "{hz}");
    }
}

#[test]
fn unison_detune_beats_and_glide_slides() {
    let flat = play(&[(UNISON, 1.0)], 69, 48_000);
    let thick = play(&[(UNISON, 5.0), (SPREAD, 30.0)], 69, 48_000);
    let movement = |x: &[f32]| {
        let blocks: Vec<f32> = x.chunks(2_400).map(rms).collect();
        let max = blocks.iter().fold(0.0f32, |m, v| m.max(*v));
        let min = blocks.iter().fold(f32::MAX, |m, v| m.min(*v));
        max / min
    };
    assert!(movement(&thick) > movement(&flat) * 1.2);
    let mut r = retro(&[(GLIDE, 1.0)]);
    r.note_on(45, 100);
    render(&mut r, 4_800);
    r.note_off(45);
    r.note_on(69, 100);
    let early = render(&mut r, 2_400);
    render(&mut r, 96_000);
    let late = render(&mut r, 9_600);
    assert!(peak_hz(&early, 100.0, 460.0) < 300.0, "still on the way");
    assert!((peak_hz(&late, 300.0, 500.0) - 440.0).abs() < 3.0);
}
