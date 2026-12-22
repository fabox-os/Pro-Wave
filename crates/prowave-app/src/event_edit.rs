//! Editing in the Event list (Logic Pro: List Editors): a value is dragged up or down in its
//! column, a selected event is deleted, a note is added at the playhead; and the event type
//! filters.
use crate::model::{
    Note, Region, CHANNEL_PRESSURE, NOTE_CHANNEL, PITCH_BEND, POLY_PRESSURE, PROGRAM_CHANGE,
    SYSEX_BYTE,
};

/// Which note or control of a region a row shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Note(usize),
    /// The first control and how many the row covers (the bytes of a SysEx message).
    Control(usize, usize),
}

/// The columns that can be dragged.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Column {
    Position,
    Channel,
    Num,
    Val,
    Length,
}

/// Beats a step of a dragged position or length moves: a sixteenth.
const STEP: f32 = 0.25;

/// The filter buttons, in their order in the list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Filter {
    Notes,
    ProgramChange,
    PitchBend,
    Controller,
    Aftertouch,
    PolyAftertouch,
    SysEx,
    AdditionalInfo,
}

impl Filter {
    pub const ALL: [Filter; 8] = [
        Self::Notes,
        Self::ProgramChange,
        Self::PitchBend,
        Self::Controller,
        Self::Aftertouch,
        Self::PolyAftertouch,
        Self::SysEx,
        Self::AdditionalInfo,
    ];

    /// The filter that hides events of kind `num` (`None`: a note).
    pub fn of(num: Option<u8>) -> Filter {
        match num {
            None => Self::Notes,
            Some(PROGRAM_CHANGE) => Self::ProgramChange,
            Some(PITCH_BEND) => Self::PitchBend,
            Some(CHANNEL_PRESSURE) => Self::Aftertouch,
            Some(POLY_PRESSURE) => Self::PolyAftertouch,
            Some(SYSEX_BYTE) => Self::SysEx,
            Some(NOTE_CHANNEL) => Self::AdditionalInfo,
            Some(_) => Self::Controller,
        }
    }

    pub fn bit(self) -> u8 {
        1 << Self::ALL.iter().position(|f| *f == self).unwrap_or(0)
    }
}

/// Changes a column of the event by `steps` (up is positive). Returns true if it changed.
pub fn nudge(r: &mut Region, source: Source, column: Column, steps: i32) -> bool {
    if steps == 0 {
        return false;
    }
    let add = |v: u8, lo: i32, hi: i32| (i32::from(v) + steps).clamp(lo, hi) as u8;
    let later = |v: f32| (v + steps as f32 * STEP).max(0.0);
    match source {
        Source::Note(i) => {
            let Some(n) = r.notes.get_mut(i) else {
                return false;
            };
            let before = *n;
            match column {
                Column::Position => n.start = later(n.start),
                Column::Channel => n.chan = add(n.chan, 0, 15),
                Column::Num => n.pitch = add(n.pitch, 0, 127),
                Column::Val => n.vel = add(n.vel, 1, 127),
                Column::Length => n.len = (n.len + steps as f32 * STEP).max(STEP / 4.0),
            }
            *n != before
        }
        Source::Control(first, count) => {
            let end = first.saturating_add(count).min(r.controls.len());
            let Some(events) = r.controls.get_mut(first..end) else {
                return false;
            };
            let mut changed = false;
            for c in events {
                let before = *c;
                let key = c.num == POLY_PRESSURE;
                match column {
                    Column::Position => c.start = later(c.start),
                    Column::Channel => c.chan = add(c.chan, 0, 15),
                    // The number of a controller; the key of a poly aftertouch.
                    Column::Num if key => {
                        let pitch = add((c.val >> 8) as u8, 0, 127);
                        c.val = u16::from(pitch) << 8 | (c.val & 0xff);
                    }
                    Column::Num if c.num < 120 => c.num = add(c.num, 0, 119),
                    Column::Val if key => {
                        let pressure = add((c.val & 0xff) as u8, 0, 127);
                        c.val = (c.val & 0xff00) | u16::from(pressure);
                    }
                    Column::Val if c.num != SYSEX_BYTE => {
                        let most = i32::from(crate::piano_ops::most(c.num));
                        let most = if c.num == NOTE_CHANNEL { 15 } else { most };
                        c.val = (i32::from(c.val) + steps).clamp(0, most) as u16;
                    }
                    _ => {}
                }
                changed |= *c != before;
            }
            changed
        }
    }
}

/// Removes the event. Returns true if there was one.
pub fn delete(r: &mut Region, source: Source) -> bool {
    match source {
        Source::Note(i) if i < r.notes.len() => {
            r.notes.remove(i);
            true
        }
        Source::Control(first, count) if first < r.controls.len() => {
            let end = first.saturating_add(count).min(r.controls.len());
            r.controls.drain(first..end);
            true
        }
        _ => false,
    }
}

/// Adds a sixteenth-note middle C at beat `at` of the region and returns its row.
pub fn add_note(r: &mut Region, at: f32) -> Source {
    r.notes.push(Note {
        start: (at / STEP).floor().max(0.0) * STEP,
        len: STEP,
        pitch: 60,
        vel: 80,
        ..Note::default()
    });
    Source::Note(r.notes.len() - 1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Control, Project};

    fn region() -> Region {
        let mut r = Project::demo().tracks[0].regions[0].clone();
        r.notes.truncate(1);
        r.notes[0] = Note {
            start: 1.0,
            len: 0.5,
            pitch: 60,
            vel: 100,
            ..Note::default()
        };
        let c = |num, val| Control {
            start: 0.0,
            num,
            val,
            chan: 0,
        };
        r.controls = vec![
            c(1, 10),
            c(POLY_PRESSURE, 60 << 8 | 5),
            c(SYSEX_BYTE, 0xf0),
            c(SYSEX_BYTE, 0xf7),
        ];
        r
    }

    #[test]
    fn columns_change_within_their_ranges() {
        let mut r = region();
        let n = Source::Note(0);
        assert!(nudge(&mut r, n, Column::Position, -8));
        assert_eq!(r.notes[0].start, 0.0);
        assert!(nudge(&mut r, n, Column::Val, 500));
        assert_eq!(r.notes[0].vel, 127);
        assert!(!nudge(&mut r, n, Column::Val, 1));
        assert!(nudge(&mut r, n, Column::Num, 2) && r.notes[0].pitch == 62);
        assert!(nudge(&mut r, n, Column::Length, 2) && r.notes[0].len == 1.0);
        assert!(nudge(&mut r, n, Column::Channel, 3) && r.notes[0].chan == 3);
        assert!(nudge(&mut r, Source::Control(0, 1), Column::Num, 200));
        assert_eq!(r.controls[0].num, 119);
        let poly = Source::Control(1, 1);
        assert!(nudge(&mut r, poly, Column::Num, 1) && nudge(&mut r, poly, Column::Val, 1));
        assert_eq!(r.controls[1].val, 61 << 8 | 6);
        // A SysEx message moves as one and its bytes are not edited.
        let sysex = Source::Control(2, 2);
        assert!(!nudge(&mut r, sysex, Column::Val, 1));
        assert!(nudge(&mut r, sysex, Column::Position, 4));
        assert_eq!((r.controls[2].start, r.controls[3].start), (1.0, 1.0));
    }

    #[test]
    fn events_are_deleted_and_added() {
        let mut r = region();
        assert!(delete(&mut r, Source::Control(2, 2)));
        assert_eq!(r.controls.len(), 2);
        assert!(delete(&mut r, Source::Note(0)) && r.notes.is_empty());
        assert!(!delete(&mut r, Source::Note(0)));
        assert_eq!(add_note(&mut r, 1.3), Source::Note(0));
        assert_eq!((r.notes[0].start, r.notes[0].len), (1.25, 0.25));
    }

    #[test]
    fn every_kind_has_one_filter() {
        assert_eq!(Filter::of(None), Filter::Notes);
        assert_eq!(Filter::of(Some(64)), Filter::Controller);
        assert_eq!(Filter::of(Some(PITCH_BEND)), Filter::PitchBend);
        let all = Filter::ALL.iter().fold(0u16, |m, f| m + u16::from(f.bit()));
        assert_eq!(all, 255);
    }
}
