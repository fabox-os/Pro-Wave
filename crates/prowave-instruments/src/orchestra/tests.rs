use super::*;
use crate::testing::{brightness, level_at, peak_hz, render, rms, SR};

fn orchestra(family: Family, changes: &[(usize, f32)]) -> Orchestra {
    let mut v: Vec<f32> = specs(family).iter().map(|p| p.default).collect();
    let clean = [(PLAYERS, 1.0), (VIB_DEPTH, 0.0)];
    for (i, x) in clean.iter().chain(changes) {
        v[*i] = *x;
    }
    Orchestra::new(family, v, SR)
}

const SUSTAIN: u8 = 24;
const STACCATO: u8 = 26;
const PIZZICATO: u8 = 28;

fn play(o: &mut Orchestra, note: u8, vel: u8, frames: usize) -> Vec<f32> {
    o.note_on(note, vel);
    render(o, frames)
}

#[test]
fn both_sections_sound_at_the_note() {
    for family in [Family::Strings, Family::Horns] {
        let x = play(&mut orchestra(family, &[]), 57, 100, 48_000);
        let found = peak_hz(&x[24_000..], 180.0, 260.0);
        assert!((found - 220.0).abs() < 2.0, "{family:?}: {found}");
    }
}

#[test]
fn key_switches_change_the_articulation_without_sounding() {
    let mut o = orchestra(Family::Strings, &[]);
    o.note_on(STACCATO, 100);
    assert_eq!(rms(&render(&mut o, 4_800)), 0.0, "a key switch is silent");
    assert_eq!(o.articulation_id(), 3);
    let x = play(&mut o, 57, 100, 48_000);
    assert!(
        rms(&x[24_000..]) < rms(&x[..4_800]) * 0.05,
        "staccato ends by itself"
    );
    o.note_off(57);
    o.note_on(SUSTAIN, 100);
    assert_eq!(o.articulation_id(), 1);
    let y = play(&mut o, 57, 100, 48_000);
    assert!(
        rms(&y[24_000..]) > rms(&x[24_000..]) * 20.0 + 0.01,
        "sustain holds"
    );
}

#[test]
fn midi_channels_pick_the_articulation_in_channel_mode() {
    let mut o = orchestra(Family::Strings, &[(SWITCH_MODE, 1.0)]);
    // Channel 5 is pizzicato (the fifth articulation).
    o.control(CHANNEL_CONTROL, 4);
    let x = play(&mut o, 57, 100, 48_000);
    assert_eq!(o.articulation_id(), 5);
    assert!(rms(&x[36_000..]) < rms(&x[..4_800]) * 0.1, "it decays");
    o.all_notes_off();
    o.control(CHANNEL_CONTROL, 0);
    let _ = play(&mut o, 57, 100, 4_800);
    assert_eq!(o.articulation_id(), 1);
}

#[test]
fn velocity_ranges_pick_the_articulation_in_velocity_mode() {
    let mut o = orchestra(Family::Horns, &[(SWITCH_MODE, 2.0)]);
    let _ = play(&mut o, 57, 1, 10);
    assert_eq!(o.articulation_id(), 1);
    let _ = play(&mut o, 59, 127, 10);
    assert_eq!(o.articulation_id(), articulations(Family::Horns).len());
}

#[test]
fn pizzicato_tremolo_and_muted_sound_as_named() {
    let level = |key: u8, mode: &str| {
        let mut o = orchestra(Family::Strings, &[]);
        if !mode.is_empty() {
            o.note_on(key, 100);
        }
        play(&mut o, 57, 100, 96_000)
    };
    let pizz = level(PIZZICATO, "pizz");
    assert!(rms(&pizz[..9_600]) > rms(&pizz[48_000..]) * 10.0);
    let trem = level(29, "tremolo");
    let blocks: Vec<f32> = trem[48_000..72_000].chunks(480).map(rms).collect();
    let (lo, hi) = blocks
        .iter()
        .fold((f32::MAX, 0.0f32), |(a, b), v| (a.min(*v), b.max(*v)));
    assert!(hi > lo * 1.5, "tremolo moves: {lo} {hi}");
    let muted = |key: u8| {
        let mut o = orchestra(Family::Horns, &[]);
        o.note_on(key, 100);
        play(&mut o, 57, 100, 48_000)
    };
    let open = muted(24);
    let closed = muted(29);
    let ratio = |x: &[f32]| level_at(x, 220.0) / rms(x);
    assert!(ratio(&closed) < ratio(&open) * 0.8);
}

#[test]
fn louder_brass_is_brighter_and_the_players_widen_the_sound() {
    let soft = play(&mut orchestra(Family::Horns, &[]), 57, 30, 48_000);
    let loud = play(&mut orchestra(Family::Horns, &[]), 57, 127, 48_000);
    assert!(brightness(&loud[24_000..], 2_000.0) > brightness(&soft[24_000..], 2_000.0) * 1.3);
    let mut wide = orchestra(Family::Strings, &[(PLAYERS, 8.0)]);
    wide.note_on(57, 100);
    let (l, r): (Vec<f32>, Vec<f32>) = (0..24_000).map(|_| wide.render()).unzip();
    let diff: Vec<f32> = l.iter().zip(&r).map(|(a, b)| a - b).collect();
    assert!(rms(&diff) > rms(&l) * 0.2);
}

#[test]
fn legato_slides_from_the_held_note_without_a_new_attack() {
    let mut o = orchestra(Family::Strings, &[]);
    o.note_on(25, 100);
    o.note_on(57, 100);
    render(&mut o, 48_000);
    o.note_on(69, 100);
    let x = render(&mut o, 24_000);
    assert!(
        rms(&x[..2_400]) > rms(&x[12_000..14_400]) * 0.6,
        "no new attack"
    );
    assert!((peak_hz(&x[12_000..], 300.0, 600.0) - 440.0).abs() < 4.0);
}

#[test]
fn a_notes_articulation_id_wins_over_the_switching_mode() {
    let mut o = orchestra(Family::Strings, &[]);
    // Pizzicato (the fifth articulation) for the next A, sent as pitch << 8 | ID.
    o.control(crate::ARTICULATION_CONTROL, 57 << 8 | 5);
    o.note_on(57, 100);
    assert_eq!(o.articulation_id(), 5);
    // The ID was for that one note only.
    o.note_on(57, 100);
    assert_eq!(o.articulation_id(), 1);
    // An ID the set does not have is ignored.
    o.control(crate::ARTICULATION_CONTROL, 57 << 8 | 200);
    o.note_on(57, 100);
    assert_eq!(o.articulation_id(), 1);
}
