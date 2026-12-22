//! Per-note expression on every instrument that takes it: one note of a chord bends, presses
//! and brightens on its own.

use crate::testing::{level_at, peak_hz, render, rms, SR};
use crate::{create, defaults, Instrument, Kind, NoteExpression};

const KINDS: [Kind; 7] = [
    Kind::Es2,
    Kind::RetroSynth,
    Kind::Alchemy,
    Kind::Sculpture,
    Kind::Clav,
    Kind::Strings,
    Kind::Horns,
];

fn new(kind: Kind) -> Box<dyn Instrument> {
    create(kind, &defaults(kind), None, SR)
}

/// A second of `pitch`, expressed as `e` from the start, after its attack.
fn played(kind: Kind, pitch: u8, e: NoteExpression) -> Vec<f32> {
    let mut i = new(kind);
    i.note_on(pitch, 100);
    i.express(pitch, e);
    let mut x = render(i.as_mut(), 36_000);
    x.split_off(12_000)
}

fn expr(bend: f32, pressure: f32, timbre: f32) -> NoteExpression {
    NoteExpression {
        bend,
        pressure,
        timbre,
    }
}

/// The fundamental of A3 (220 Hz) or of what it was bent to, whatever octave the instrument
/// plays in.
fn fundamental(x: &[f32], around: f32) -> f32 {
    peak_hz(x, around * 0.94, around * 1.06)
}

#[test]
fn a_bend_moves_only_the_note_it_belongs_to() {
    for kind in KINDS {
        let plain = played(kind, 57, NoteExpression::default());
        let bent = played(kind, 57, expr(2.0, 0.0, 0.0));
        let base = peak_hz(&plain, 90.0, 260.0);
        let up = base * (2.0f32 / 12.0).exp2();
        let found = fundamental(&bent, up);
        assert!(
            (found / up - 1.0).abs() < 0.012,
            "{kind:?}: {found} not {up}"
        );
        assert!(
            level_at(&bent, up) > level_at(&bent, base) * 2.0,
            "{kind:?} still sounds at {base}"
        );

        // In a chord the other note stays where it was.
        let mut i = new(kind);
        i.note_on(57, 100);
        i.note_on(70, 100);
        i.express(70, expr(2.0, 0.0, 0.0));
        let x = render(i.as_mut(), 36_000).split_off(12_000);
        let low = fundamental(&x, base);
        assert!(
            (low / base - 1.0).abs() < 0.012,
            "{kind:?}: the other note went to {low}"
        );
    }
}

#[test]
fn pressure_makes_the_note_louder() {
    for kind in KINDS {
        let soft = rms(&played(kind, 57, NoteExpression::default()));
        let hard = rms(&played(kind, 57, expr(0.0, 1.0, 0.0)));
        assert!(hard > soft * 1.4, "{kind:?}: {hard} against {soft}");
    }
}

#[test]
fn timbre_opens_and_closes_the_tone() {
    for kind in KINDS {
        // The harmonics of the note above 3 kHz against its fundamental and the next ones.
        let tone = |timbre| {
            let x = played(kind, 45, expr(0.0, 0.0, timbre));
            let base = peak_hz(&x, 100.0, 120.0);
            let sum = |range: std::ops::RangeInclusive<u8>| -> f32 {
                range.map(|k| level_at(&x, base * f32::from(k))).sum()
            };
            sum(30..=60) / sum(1..=4).max(1e-9)
        };
        let (dark, bright) = (tone(-1.0), tone(1.0));
        assert!(bright > dark * 1.5, "{kind:?}: {bright} against {dark}");
    }
}

#[test]
fn a_new_note_starts_without_the_last_ones_expression() {
    for kind in KINDS {
        let mut i = new(kind);
        i.note_on(57, 100);
        i.express(57, expr(7.0, 0.0, 0.0));
        i.note_off(57);
        render(i.as_mut(), 96_000);
        i.note_on(57, 100);
        let x = render(i.as_mut(), 36_000).split_off(12_000);
        let base = peak_hz(&played(kind, 57, NoteExpression::default()), 90.0, 260.0);
        let found = peak_hz(&x, 90.0, 400.0);
        assert!(
            (found / base - 1.0).abs() < 0.02,
            "{kind:?}: {found} not {base}"
        );
    }
}

#[test]
fn expressing_a_note_does_not_allocate() {
    for kind in KINDS {
        let mut i = new(kind);
        i.note_on(57, 100);
        assert_no_alloc::assert_no_alloc(|| {
            for n in 0..4_800 {
                if n % 100 == 0 {
                    i.express(57, expr((n % 7) as f32, 0.5, -0.5));
                }
                i.render();
            }
        });
    }
}
