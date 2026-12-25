use super::*;
use crate::testing::{rms, sine, tone, with};

fn one(pedal: usize, knobs: Option<[f32; 4]>) -> Pedalboard {
    let mut s = SlotSettings::new(pedal);
    if let Some(k) = knobs {
        s.knobs = k;
    }
    let mut board = with(Pedalboard::new(48_000.0), &PARAMS, &[]);
    board.set_bank(&bank_of(&[s]));
    board.reset();
    board
}

fn run(board: &mut Pedalboard, hz: f32, secs: f32) -> Vec<f32> {
    sine(hz, secs, 0.3, 48_000.0)
        .into_iter()
        .map(|x| board.process(x, x, None).0)
        .collect()
}

#[test]
fn every_pedal_sounds_and_stays_bounded() {
    assert!(PEDALS.len() >= 35);
    for (i, info) in PEDALS.iter().enumerate() {
        assert!(GROUPS.contains(&info.group), "{}", info.name);
        for set in [None, Some([0.0; 4]), Some([10.0; 4])] {
            let mut board = one(i + 1, set);
            let out = run(&mut board, 220.0, 0.6);
            assert!(
                out.iter().all(|x| x.is_finite() && x.abs() < 12.0),
                "{} {set:?}",
                info.name
            );
            if set.is_none() {
                assert!(rms(&out[14_400..]) > 0.005, "{} is silent", info.name);
            }
        }
    }
}

#[test]
fn a_drive_pedal_adds_harmonics_and_an_empty_board_changes_nothing() {
    let mut board = one(6, None);
    let out = run(&mut board, 200.0, 0.5);
    assert!(tone(&out[12_000..], 600.0, 48_000.0) > 0.03);
    let mut board = one(0, None);
    let input = sine(200.0, 0.1, 0.3, 48_000.0);
    let out = run(&mut board, 200.0, 0.1);
    assert!(out.iter().zip(&input).all(|(a, b)| (a - b).abs() < 1e-5));
}

#[test]
fn the_pitch_shifter_moves_the_note() {
    // Semitones knob 10 = +12, full mix.
    let mut board = one(30, Some([10.0, 5.0, 10.0, 10.0]));
    let out = run(&mut board, 220.0, 1.0);
    // The crossfade spreads some of the note into close sidebands.
    let up = tone(&out[24_000..], 440.0, 48_000.0);
    assert!(up > 0.1, "{up}");
    assert!(tone(&out[24_000..], 220.0, 48_000.0) < up / 10.0);
}

#[test]
fn a_macro_drives_the_knob_it_is_mapped_to() {
    let mut s = SlotSettings::new(13);
    s.macros[0] = 2;
    let mut board = with(Pedalboard::new(48_000.0), &PARAMS, &[]);
    board.set_bank(&bank_of(&[s]));
    let level = |board: &mut Pedalboard, b: f32| {
        let mut v: Vec<f32> = PARAMS.iter().map(|p| p.default).collect();
        v[idx::MACRO_A + 1] = b;
        board.set(&v);
        board.reset();
        rms(&run(board, 200.0, 0.2)[4_800..])
    };
    assert!(level(&mut board, 0.0) < 1e-6);
    assert!(level(&mut board, 8.0) > 0.2);
}

#[test]
fn a_damaged_bank_is_read_safely() {
    let mut board = Pedalboard::new(48_000.0);
    board.set_bank(&[f32::NAN; 200]);
    assert_eq!(board.count, MAX_SLOTS);
    board.set_bank(&[99.0; 23]);
    assert_eq!(board.count, 2);
    let (l, _) = board.process(0.3, 0.3, None);
    assert!(l.is_finite());
}
