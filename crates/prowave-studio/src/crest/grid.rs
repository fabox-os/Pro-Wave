//! The pitch grid: where each note is on it, and the changes of pitch a note has.
use super::ROW_H;
use crate::flex_edit::{self, FlexEdit};
pub use crate::model::Project;
use crate::piano_roll::Area;
use prowave_engine::{DetectedNote, FlexMode, PitchShift};

/// Two times this close (seconds) are the same moment.
const SAME: f64 = 1e-6;
/// Semitones shown above and below the notes.
pub const MARGIN: i32 = 3;

/// Maps cached source boundaries into the result time used by Flex Pitch edits.
pub fn placed_notes(notes: &[DetectedNote], edit: Option<&FlexEdit>) -> Vec<DetectedNote> {
    let place = |src| edit.map_or(src, |f| f.place_of(src));
    notes
        .iter()
        .map(|n| DetectedNote {
            start: place(n.start),
            end: place(n.end),
            ..*n
        })
        .collect()
}

/// The semitones the changes in `pitch` move `note` by (none: 0).
pub fn shift_of(pitch: &[PitchShift], note: &DetectedNote) -> f32 {
    pitch
        .iter()
        .find(|x| (x.start - note.start).abs() < SAME && (x.end - note.end).abs() < SAME)
        .map_or(0.0, |x| x.semitones)
}

/// Sets the change of `note` to `semitones`: a change that is none is taken away.
pub fn set_shift(pitch: &mut Vec<PitchShift>, note: &DetectedNote, semitones: f32) {
    pitch.retain(|x| !((x.start - note.start).abs() < SAME && (x.end - note.end).abs() < SAME));
    if semitones.abs() > 0.01 {
        pitch.push(PitchShift {
            start: note.start,
            end: note.end,
            semitones,
        });
        pitch.sort_by(|a, b| a.start.total_cmp(&b.start));
    }
}

/// The pitch of `note` with the change in `pitch`.
pub fn pitch_now(pitch: &[PitchShift], note: &DetectedNote) -> f32 {
    note.pitch + shift_of(pitch, note)
}

/// Puts the change of `note` of region `(t, r)` at `semitones`, making the region's Flex edit
/// first when it has none. Returns whether anything changed.
pub fn apply(p: &mut Project, (t, r): (usize, usize), note: &DetectedNote, semitones: f32) -> bool {
    let mode = p
        .tracks
        .get(t)
        .and_then(|x| x.regions.get(r))
        .and_then(|x| x.audio.as_ref())
        .and_then(|a| a.flex.as_ref())
        .map_or(FlexMode::Monophonic, |f| f.mode);
    flex_edit::set_mode(p, t, r, mode);
    let Some(f) = p
        .tracks
        .get_mut(t)
        .and_then(|x| x.regions.get_mut(r))
        .and_then(|x| x.audio.as_mut())
        .and_then(|a| a.flex.as_mut())
    else {
        return false;
    };
    let before = shift_of(&f.pitch, note);
    if (before - semitones).abs() < 1e-4 {
        return false;
    }
    set_shift(&mut f.pitch, note, semitones);
    true
}

/// A double-click on a note: onto the nearest note of the key of `fifths`, from the pitch
/// `now` it shows, earlier moves included.
pub fn snap(
    p: &mut Project,
    at: (usize, usize),
    note: &DetectedNote,
    now: f32,
    fifths: i8,
) -> bool {
    let to = flex_edit::nearest_in_key(now, fifths);
    apply(p, at, note, to - note.pitch)
}

/// The name of MIDI note `m` (60 is C3, as in the Piano Roll).
pub fn note_name(m: i32) -> String {
    const NAMES: [&str; 12] = [
        "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
    ];
    format!(
        "{}{}",
        NAMES[m.rem_euclid(12) as usize],
        m.div_euclid(12) - 2
    )
}

/// The layout of the grid: time across `width`, a row for each semitone from `high` down.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grid {
    pub low: i32,
    pub high: i32,
    /// The seconds across the grid.
    pub end: f64,
    pub width: f32,
}

impl Grid {
    pub fn new(notes: &[DetectedNote], pitch: &[PitchShift], width: f32) -> Self {
        let end = notes.iter().map(|n| n.end).fold(0.0, f64::max).max(1.0);
        let (lo, hi) = notes.iter().fold((f32::MAX, f32::MIN), |(lo, hi), n| {
            let m = pitch_now(pitch, n).min(n.pitch);
            let x = pitch_now(pitch, n).max(n.pitch);
            (lo.min(m), hi.max(x))
        });
        Self {
            low: lo.floor() as i32 - MARGIN,
            high: hi.ceil() as i32 + MARGIN,
            end,
            width,
        }
    }

    pub fn height(&self) -> f32 {
        (self.high - self.low + 1) as f32 * ROW_H
    }

    /// The bottom of the row of semitone `m`, from the grid's top.
    pub fn row_bottom(&self, m: i32) -> f32 {
        self.height() - (m - self.low) as f32 * ROW_H
    }

    /// Whether `m` is a black key.
    pub fn black(&self, m: i32) -> bool {
        matches!(m.rem_euclid(12), 1 | 3 | 6 | 8 | 10)
    }

    pub fn x(&self, secs: f64) -> f32 {
        (secs / self.end) as f32 * self.width
    }

    /// The bar of `note` at pitch `m`, from the grid's top left.
    pub fn note(&self, note: &DetectedNote, m: f32) -> Area {
        let y = self.height() - (m - self.low as f32 + 0.5) * ROW_H;
        let x = self.x(note.start);
        let w = self.x(note.end).max(x + 3.0) - x;
        Area::new(x, y - ROW_H * 0.4, w, ROW_H * 0.8)
    }
}
