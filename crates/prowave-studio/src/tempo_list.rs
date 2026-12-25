//! The List Editors' Tempo and Signature tabs (Logic: Tempo List and Signature List): one row
//! per change. The + adds one at the playhead, a double-click types a value, dragging a value
//! changes it, and Del removes the selected change (the first one stays).
pub use crate::model::Project;

use crate::event_type::parse_position;
use crate::list_text::position_text;
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Cell {
    Position,
    Value,
}

#[derive(Default)]
pub struct ChangeList {
    pub selected: Option<usize>,
    /// The row and cell being typed into, its text, and whether it is yet to be drawn.
    pub typing: Option<(usize, Cell, String, bool)>,
    /// Pixels dragged and not yet turned into a step.
    pub rest: f32,
    pub scroll: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Tempo,
    Signature,
}

/// Signature row `i`: the 1-based bar it starts at and the signature.
pub fn signature(p: &Project, i: usize) -> Option<(u32, u8, u8)> {
    match i.checked_sub(1) {
        None => Some((1, p.sig.0, p.sig.1)),
        Some(i) => p.sig_changes.get(i).map(|c| (c.bar, c.num, c.den)),
    }
}

/// Where row `i` starts, in beats, and its value as shown.
pub fn row(p: &Project, kind: Kind, i: usize) -> Option<(f64, String)> {
    match kind {
        Kind::Tempo => {
            let t = *p.tempo_points().get(i)?;
            Some((t.beat, format!("{:.4}", t.bpm)))
        }
        Kind::Signature => {
            let (bar, num, den) = signature(p, i)?;
            Some((p.bar_to_beats(f64::from(bar - 1)), format!("{num}/{den}")))
        }
    }
}

/// The text of a cell of row `i`, as it is shown and as typing into it starts.
pub fn text(p: &Project, kind: Kind, i: usize, cell: Cell) -> Option<String> {
    let (beats, value) = row(p, kind, i)?;
    Some(match cell {
        Cell::Position => position_text(p, beats),
        Cell::Value => value,
    })
}

pub fn count(p: &Project, kind: Kind) -> usize {
    match kind {
        Kind::Tempo => p.tempo_changes.len() + 1,
        Kind::Signature => p.sig_changes.len() + 1,
    }
}

/// Adds a change at the playhead and returns its row.
pub fn add(p: &mut Project, kind: Kind) -> Option<usize> {
    let beat = p.position_beats.max(0.0);
    match kind {
        Kind::Tempo => {
            let bpm = p.tempo_at(beat);
            let i = p.add_tempo_change(beat, bpm);
            p.song_rev += 1;
            Some(if i == usize::MAX { 0 } else { i + 1 })
        }
        Kind::Signature => {
            let bar = p.beats_to_bar(beat).floor() as u32 + 1;
            let now = (0..count(p, kind))
                .filter_map(|i| signature(p, i))
                .take_while(|s| s.0 <= bar)
                .last()?;
            if now.0 != bar {
                p.set_signature_from(bar, (now.1, now.2));
            }
            (0..count(p, kind)).find(|&i| signature(p, i).is_some_and(|s| s.0 == bar))
        }
    }
}

pub fn delete(p: &mut Project, kind: Kind, i: usize) -> bool {
    let Some(at) = i.checked_sub(1) else {
        return false;
    };
    match kind {
        Kind::Tempo => {
            if at >= p.tempo_changes.len() {
                return false;
            }
            p.tempo_changes.remove(at);
            p.song_rev += 1;
            true
        }
        Kind::Signature => match signature(p, i) {
            Some((bar, ..)) => p.remove_signature_at(bar),
            None => false,
        },
    }
}

/// Applies typed text to a cell of row `i`; returns the row the change is in afterwards.
pub fn commit(p: &mut Project, kind: Kind, i: usize, cell: Cell, text: &str) -> Option<usize> {
    match (kind, cell) {
        (Kind::Tempo, Cell::Value) => {
            set_tempo(p, i, text.trim().replace(',', ".").parse().ok()?);
            Some(i)
        }
        (Kind::Tempo, Cell::Position) => {
            let beat = parse_position(p, text)?;
            let point = *p.tempo_changes.get(i.checked_sub(1)?)?;
            if beat <= 0.0 {
                return None;
            }
            p.tempo_changes.remove(i - 1);
            let at = p.add_tempo_change(beat, point.bpm);
            if let Some(moved) = p.tempo_changes.get_mut(at) {
                moved.ramp = point.ramp;
            }
            p.song_rev += 1;
            Some(at + 1)
        }
        (Kind::Signature, Cell::Value) => {
            let bar = signature(p, i)?.0;
            p.set_signature_from(bar, parse_signature(text)?);
            Some(i)
        }
        (Kind::Signature, Cell::Position) => {
            let (old, num, den) = signature(p, i).filter(|_| i > 0)?;
            // A bar number, or a position whose bar is taken.
            let bar = p.beats_to_bar(parse_position(p, text)?).floor() as u32 + 1;
            if bar < 2 || bar == old {
                return None;
            }
            p.remove_signature_at(old);
            p.set_signature_from(bar, (num, den));
            (0..count(p, kind)).find(|&i| signature(p, i).is_some_and(|s| s.0 == bar))
        }
    }
}

/// One step of dragging a row's value.
pub fn nudge(p: &mut Project, kind: Kind, i: usize, steps: i32) {
    match kind {
        Kind::Tempo => {
            if let Some(t) = p.tempo_points().get(i) {
                set_tempo(p, i, (t.bpm.round() + steps as f32).max(1.0));
            }
        }
        Kind::Signature => {
            if let Some((bar, num, den)) = signature(p, i) {
                let num = (i32::from(num) + steps).clamp(1, 99) as u8;
                p.set_signature_from(bar, (num, den));
            }
        }
    }
}

/// Sets the tempo of point `i` (0 is the song's start tempo).
fn set_tempo(p: &mut Project, i: usize, bpm: f32) -> bool {
    if !bpm.is_finite() {
        return false;
    }
    let bpm = bpm.clamp(crate::model::MIN_BPM, crate::model::MAX_BPM);
    let slot = match i.checked_sub(1) {
        None => Some(&mut p.tempo),
        Some(i) => p.tempo_changes.get_mut(i).map(|t| &mut t.bpm),
    };
    let Some(slot) = slot.filter(|s| **s != bpm) else {
        return false;
    };
    *slot = bpm;
    p.song_rev += 1;
    true
}

/// "3/4" as a signature.
fn parse_signature(text: &str) -> Option<(u8, u8)> {
    let (num, den) = text.split_once('/')?;
    let num = num.trim().parse().ok().filter(|n| (1..=99).contains(n))?;
    let den = den.trim().parse().ok()?;
    [1, 2, 4, 8, 16, 32].contains(&den).then_some((num, den))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn tempo_changes_are_added_typed_dragged_and_deleted() {
        let mut p = Project::empty();
        p.position_beats = 8.0;
        let i = add(&mut p, Kind::Tempo).unwrap();
        assert_eq!((i, count(&p, Kind::Tempo)), (1, 2));
        assert_eq!(commit(&mut p, Kind::Tempo, i, Cell::Value, "90,5"), Some(1));
        assert_eq!(p.tempo_changes[0].bpm, 90.5);
        nudge(&mut p, Kind::Tempo, 1, 2);
        assert_eq!(p.tempo_changes[0].bpm, 93.0);
        assert_eq!(
            commit(&mut p, Kind::Tempo, 1, Cell::Position, "2 1"),
            Some(1)
        );
        assert_eq!(p.tempo_changes[0].beat, 4.0);
        assert_eq!(commit(&mut p, Kind::Tempo, 0, Cell::Position, "2 1"), None);
        assert_eq!(commit(&mut p, Kind::Tempo, 1, Cell::Value, "fast"), None);
        assert!(!delete(&mut p, Kind::Tempo, 0), "the start tempo stays");
        assert!(delete(&mut p, Kind::Tempo, 1) && p.tempo_changes.is_empty());
    }

    #[test]
    fn signature_changes_are_added_typed_moved_and_deleted() {
        let mut p = Project::empty();
        p.position_beats = 8.0;
        let i = add(&mut p, Kind::Signature).unwrap();
        assert_eq!(signature(&p, i), Some((3, 4, 4)));
        assert_eq!(
            commit(&mut p, Kind::Signature, i, Cell::Value, "7/8"),
            Some(1)
        );
        assert_eq!(signature(&p, 1), Some((3, 7, 8)));
        assert_eq!(commit(&mut p, Kind::Signature, 1, Cell::Value, "7/9"), None);
        assert_eq!(
            commit(&mut p, Kind::Signature, 1, Cell::Position, "5"),
            Some(1)
        );
        assert_eq!(signature(&p, 1), Some((5, 7, 8)));
        assert_eq!(
            commit(&mut p, Kind::Signature, 0, Cell::Position, "5"),
            None
        );
        nudge(&mut p, Kind::Signature, 0, -1);
        assert_eq!(p.sig, (3, 4));
        assert!(!delete(&mut p, Kind::Signature, 0));
        assert!(delete(&mut p, Kind::Signature, 1) && p.sig_changes.is_empty());
    }
}
