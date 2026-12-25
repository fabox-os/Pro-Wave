use super::*;
use prowave_fx::pedalboard::GROUPS;

#[test]
fn pedals_move_and_leave() {
    let mut row = vec![SlotSettings::new(1), SlotSettings::new(2)];
    apply(&mut row, RowEdit::Right(0));
    assert_eq!((row[0].pedal, row[1].pedal), (2, 1));
    apply(&mut row, RowEdit::Left(0));
    assert_eq!(row.len(), 2);
    apply(&mut row, RowEdit::Remove(0));
    assert_eq!((row.len(), row[0].pedal), (1, 1));
    for group in GROUPS {
        assert!(PEDALS.iter().any(|p| p.group == group), "{group}");
    }
}
