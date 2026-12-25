//! What Pedalboard's window (Logic: Pedalboard) does with its row of pedals: move, remove, add
//! and swap them, turn their knobs and assign the knobs to the macros.
use crate::rgb::Rgb;
use prowave_fx::pedalboard::{SlotSettings, MAX_SLOTS, PEDALS};

/// The names of a knob's macro choices: none, then Macro A to H.
pub const MACROS: [&str; 9] = ["–", "A", "B", "C", "D", "E", "F", "G", "H"];

/// The colour of a group of pedals.
pub fn group_colour(group: &str) -> Rgb {
    match group {
        "Drive" => Rgb(0xc4, 0x52, 0x32),
        "Dynamics" => Rgb(0x2f, 0x6f, 0xb0),
        "Filter" => Rgb(0x2c, 0x8a, 0x76),
        "Modulation" => Rgb(0x6b, 0x52, 0xb4),
        "Pitch" => Rgb(0x3f, 0x8f, 0x3c),
        _ => Rgb(0x8a, 0x6d, 0x22),
    }
}

/// What a slot asks of the row.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RowEdit {
    Left(usize),
    Right(usize),
    Remove(usize),
}

/// The row after `edit`.
pub fn apply(row: &mut Vec<SlotSettings>, edit: RowEdit) {
    match edit {
        RowEdit::Left(i) if i > 0 && i < row.len() => row.swap(i - 1, i),
        RowEdit::Right(i) if i + 1 < row.len() => row.swap(i, i + 1),
        RowEdit::Remove(i) if i < row.len() => {
            row.remove(i);
        }
        _ => {}
    }
}

/// Puts pedal `number` (1-based) into the slot, with its own knobs; the footswitch stays.
pub fn swap(slot: &mut SlotSettings, number: usize) {
    let on = slot.on;
    *slot = SlotSettings::new(number);
    slot.on = on;
}

/// Adds pedal `number` at the end of a row that has room.
pub fn add(row: &mut Vec<SlotSettings>, number: usize) {
    if row.len() < MAX_SLOTS && (1..=PEDALS.len()).contains(&number) {
        row.push(SlotSettings::new(number));
    }
}

/// The position of a knob, 0 to 10 in tenths, at `norm` of its travel.
pub fn knob_value(norm: f32) -> f32 {
    (norm.clamp(0.0, 1.0) * 100.0).round() / 10.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_row_takes_no_more_than_its_slots_and_no_unknown_pedal() {
        let mut row = vec![SlotSettings::new(1); MAX_SLOTS];
        add(&mut row, 2);
        assert_eq!(row.len(), MAX_SLOTS);
        row.truncate(1);
        add(&mut row, 0);
        add(&mut row, PEDALS.len() + 1);
        assert_eq!(row.len(), 1);
        row[0].on = false;
        swap(&mut row[0], 2);
        assert_eq!((row[0].pedal, row[0].on), (2, false));
        assert_eq!(knob_value(0.555), 5.6);
        assert_eq!(knob_value(9.0), 10.0);
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod flow_tests;
