//! What the notes of a region are written as: the notes and rests with their ties and
//! accidentals, sorted by position.
use super::alterations;
use super::spell;
use super::staff_of;
use super::Spelling;
use super::Staff;
use crate::model::Enharmonic;
use crate::model::Forced;
use crate::model::Note;
use crate::model::NoteScore;
use std::collections::HashMap;

/// The note values drawn, in quarter notes, longest first.
const VALUES: [f32; 8] = [4.0, 3.0, 2.0, 1.5, 1.0, 0.75, 0.5, 0.25];
pub const EPS: f32 = 1e-4;

/// The note value nearest to `len` quarter notes.
#[cfg(any(test, feature = "test-support"))]
pub fn display_duration(len: f32) -> f32 {
    VALUES
        .into_iter()
        .min_by(|a, b| (a - len).abs().total_cmp(&(b - len).abs()))
        .unwrap_or(1.0)
}

/// An accidental written before a note.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Accidental {
    Sharp,
    Flat,
    Natural,
}

/// One written note: a note of the region, or a piece of it when it is tied across a bar line
/// or because its length is not one note value.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NoteItem {
    /// Beats from the region's start.
    pub at: f32,
    pub staff: Staff,
    pub step: i32,
    pub accidental: Option<Accidental>,
    /// The note value, in quarter notes.
    pub value: f32,
    /// Tied to the piece that starts here.
    pub tie_to: Option<f32>,
    /// Index of the note in the region.
    pub note: usize,
    /// How the user changed its writing.
    pub score: NoteScore,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RestItem {
    pub at: f32,
    pub staff: Staff,
    /// The value drawn: 4 for a whole rest (also a whole bar's).
    pub value: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Item {
    Note(NoteItem),
    Rest(RestItem),
}

impl Item {
    pub fn at(&self) -> f32 {
        match self {
            Item::Note(n) => n.at,
            Item::Rest(r) => r.at,
        }
    }
}

/// Splits the stretch `[from, to)` at the bar lines in `bars` (sorted) and returns the pieces.
fn cut_at_bars(from: f32, to: f32, bars: &[f32]) -> Vec<(f32, f32)> {
    let mut out = Vec::new();
    let mut at = from;
    let first = bars.partition_point(|b| *b <= from + EPS);
    for &b in &bars[first..] {
        if b >= to - EPS {
            break;
        }
        out.push((at, b));
        at = b;
    }
    out.push((at, to));
    out
}

/// A length as note values, largest first: tied pieces.
fn note_values(mut len: f32) -> Vec<f32> {
    let mut out = Vec::new();
    while len > EPS && out.len() < 64 {
        let v = VALUES.into_iter().find(|v| *v <= len + EPS).unwrap_or(0.25);
        out.push(v);
        len -= v;
    }
    out
}

/// A gap as rests, from `at` to `to` in the bar `bar_start..bar_end`: each rest starts on a
/// multiple of its own length, so the beats stay visible, and a whole bar is one rest.
fn rest_values(at: f32, to: f32, bar_start: f32, bar_end: f32) -> Vec<(f32, f32)> {
    if at <= bar_start + EPS && to >= bar_end - EPS {
        return vec![(at, 4.0)];
    }
    let mut out = Vec::new();
    let mut t = at;
    while t < to - EPS && out.len() < 64 {
        let into = t - bar_start;
        let v = [4.0f32, 2.0, 1.0, 0.5, 0.25]
            .into_iter()
            .find(|v| *v <= to - t + EPS && ((into / v) - (into / v).round()).abs() < 1e-3)
            .unwrap_or(0.25);
        out.push((t, v));
        t += v;
    }
    out
}

/// The plain note values, in quarter notes.
const PLAIN: [f32; 5] = [0.25, 0.5, 1.0, 2.0, 4.0];

/// The length a note is written with, in quarter notes. Automatically, a length off the
/// sixteenth grid that nearly fills a plain value (as a key let go early) is written as that
/// value. Forced interpretation writes the next plain value up to the next note of the same
/// staff; defeated, the length is written as played, to the nearest sixteenth.
fn written_length(n: &Note, all: &[Note]) -> f32 {
    let played = n.len.max(0.0);
    let grid = ((played * 4.0).round() / 4.0).max(0.25);
    let up = PLAIN
        .into_iter()
        .find(|v| *v >= played - EPS)
        .unwrap_or(4.0);
    match n.score.interpretation {
        Forced::Down => grid,
        Forced::Auto => {
            if (played - grid).abs() > 0.02 && played >= 0.8 * up {
                up
            } else {
                grid
            }
        }
        Forced::Up => {
            let next = all
                .iter()
                .filter(|o| o.start > n.start + EPS && staff_of(o.pitch) == staff_of(n.pitch))
                .map(|o| o.start)
                .fold(f32::INFINITY, f32::min);
            let room = ((next - n.start) * 4.0).round() / 4.0;
            up.min(room).max(grid)
        }
    }
}

/// The two names of a pitch, where the user asked for the sharp or flat one and it has it.
fn respelled(pitch: u8, usual: Spelling, wanted: Enharmonic) -> Spelling {
    let shift: i8 = match wanted {
        Enharmonic::Default => return usual,
        Enharmonic::Sharp => 1,
        Enharmonic::Flat => -1,
    };
    let natural = i32::from(pitch) - i32::from(shift);
    match [0, 2, 4, 5, 7, 9, 11]
        .iter()
        .position(|&n| n == natural.rem_euclid(12))
    {
        Some(letter) => Spelling {
            step: natural.div_euclid(12) * 7 + letter as i32,
            alter: shift,
        },
        None => usual,
    }
}

/// Cuts a note's stretch at the bar lines, and where its beats must show: automatically at
/// the middle of a 4/4 bar it starts off the beat before; with syncopation defeated at every
/// beat it starts off; forced, only at the bar lines.
fn cut_for_beats(from: f32, to: f32, bars: &[f32], syncopation: Forced) -> Vec<(f32, f32)> {
    let mut out = Vec::new();
    for (a, b) in cut_at_bars(from, to, bars) {
        let bar = bars.partition_point(|x| *x <= a + EPS).saturating_sub(1);
        let start = bars.get(bar).copied().unwrap_or(0.0);
        let length = bars.get(bar + 1).map_or(4.0, |end| end - start);
        let into = a - start;
        let off_beat = (into - into.round()).abs() > 1e-3;
        let mut cuts = Vec::new();
        match syncopation {
            Forced::Up => {}
            Forced::Auto => {
                let middle = start + 2.0;
                if off_beat && (length - 4.0).abs() < 1e-3 && a < middle - EPS && b > middle + EPS {
                    cuts.push(middle);
                }
            }
            Forced::Down => {
                if off_beat {
                    let mut beat = start + into.floor() + 1.0;
                    while beat < b - EPS && cuts.len() < 64 {
                        cuts.push(beat);
                        beat += 1.0;
                    }
                }
            }
        }
        let mut at = a;
        for c in cuts {
            out.push((at, c));
            at = c;
        }
        out.push((at, b));
    }
    out
}

/// What the score of `notes` is: the written notes with their ties and accidentals, and the
/// rests, sorted by position. `bars` holds the start of every bar (beats from the region's
/// start, the first at 0) and, last, the end of the region.
pub fn layout(notes: &[Note], bars: &[f32], fifths: i8) -> Vec<Item> {
    let end = bars.last().copied().unwrap_or(0.0);
    let q = |x: f32| (x * 4.0).round() / 4.0;
    // The note as the score reads it: start and length in sixteenths, a spelling and a staff.
    struct Read {
        note: usize,
        start: f32,
        len: f32,
        spelling: Spelling,
        staff: Staff,
        score: NoteScore,
    }
    let mut reads: Vec<Read> = notes
        .iter()
        .enumerate()
        .filter(|(_, n)| n.start.is_finite() && n.len.is_finite())
        .map(|(note, n)| Read {
            note,
            start: q(n.start.max(0.0)),
            len: written_length(n, notes),
            spelling: respelled(n.pitch, spell(n.pitch, fifths), n.score.spelling),
            staff: staff_of(n.pitch),
            score: n.score,
        })
        .filter(|r| r.start < end - EPS)
        .collect();
    reads.sort_by(|a, b| {
        a.start
            .total_cmp(&b.start)
            .then(a.spelling.step.cmp(&b.spelling.step))
    });

    let alt = alterations(fifths);
    let mut items: Vec<Item> = Vec::new();
    // The accidentals in force in the bar being written, by step.
    let mut bar_index = usize::MAX;
    let mut held: HashMap<i32, i8> = HashMap::new();
    for r in &reads {
        let bar = bars
            .partition_point(|b| *b <= r.start + EPS)
            .saturating_sub(1);
        if bar != bar_index {
            bar_index = bar;
            held.clear();
        }
        let letter = r.spelling.step.rem_euclid(7) as usize;
        let state = held.get(&r.spelling.step).copied().unwrap_or(alt[letter]);
        let accidental = (state != r.spelling.alter).then_some(match r.spelling.alter {
            1 => Accidental::Sharp,
            -1 => Accidental::Flat,
            _ => Accidental::Natural,
        });
        held.insert(r.spelling.step, r.spelling.alter);
        // Pieces: cut at the bar lines, each cut into note values; tied from one to the next.
        let stop = (r.start + r.len).min(end);
        let mut pieces: Vec<(f32, f32)> = Vec::new();
        for (a, b) in cut_for_beats(r.start, stop, bars, r.score.syncopation) {
            let mut t = a;
            for v in note_values(b - a) {
                pieces.push((t, v));
                t += v;
            }
        }
        for (k, &(at, value)) in pieces.iter().enumerate() {
            items.push(Item::Note(NoteItem {
                at,
                staff: r.staff,
                step: r.spelling.step,
                // Only the first piece carries the accidental.
                accidental: if k == 0 { accidental } else { None },
                value,
                tie_to: pieces.get(k + 1).map(|next| next.0),
                note: r.note,
                score: r.score,
            }));
        }
    }

    // Rests: what each staff does not play, bar by bar.
    for staff in [Staff::Treble, Staff::Bass] {
        let mut busy: Vec<(f32, f32)> = reads
            .iter()
            .filter(|r| r.staff == staff)
            .map(|r| (r.start, (r.start + r.len).min(end)))
            .collect();
        busy.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut merged: Vec<(f32, f32)> = Vec::new();
        for (a, b) in busy {
            match merged.last_mut() {
                Some(last) if a <= last.1 + EPS => last.1 = last.1.max(b),
                _ => merged.push((a, b)),
            }
        }
        let mut j = 0;
        for w in 0..bars.len().saturating_sub(1) {
            let (bar_start, bar_end) = (bars[w], bars[w + 1]);
            while j < merged.len() && merged[j].1 <= bar_start + EPS {
                j += 1;
            }
            let mut t = bar_start;
            let mut k = j;
            while k < merged.len() && merged[k].0 < bar_end - EPS {
                let (a, b) = merged[k];
                if a > t + EPS {
                    for (at, value) in rest_values(t, a.min(bar_end), bar_start, bar_end) {
                        items.push(Item::Rest(RestItem { at, staff, value }));
                    }
                }
                t = t.max(b);
                k += 1;
            }
            if t < bar_end - EPS {
                for (at, value) in rest_values(t, bar_end, bar_start, bar_end) {
                    items.push(Item::Rest(RestItem { at, staff, value }));
                }
            }
        }
    }
    items.sort_by(|a, b| a.at().total_cmp(&b.at()));
    items
}

/// A number that changes with the notes, the key and the bars, so a layout is made again only
/// when one of them changed.
pub fn fingerprint(notes: &[Note], bars: &[f32], fifths: i8) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    let mut mix = |w: u64| h = (h ^ w).wrapping_mul(0x0000_0100_0000_01b3);
    mix(fifths as u64);
    for b in bars {
        mix(u64::from(b.to_bits()));
    }
    for n in notes {
        mix(u64::from(n.start.to_bits()) << 32 | u64::from(n.len.to_bits()));
        mix(u64::from(n.pitch));
        let s = n.score;
        if !s.is_default() {
            let bytes = [
                s.stem as u8,
                s.tie as u8,
                s.beam as u8,
                s.spelling as u8,
                s.syncopation as u8,
                s.interpretation as u8,
                s.finger,
            ];
            bytes.iter().for_each(|&b| mix(u64::from(b) + 1));
            mix(u64::from(s.dx as u8) << 16
                | u64::from(s.dy as u8) << 8
                | u64::from(s.stem_len as u8));
        }
    }
    h
}

/// The steps the sharps and flats of a key signature are written on, first to last.
pub fn signature_steps(fifths: i8, staff: Staff) -> Vec<i32> {
    // Treble sharps: F5 C5 G5 D5 A4 E5 B4. Flats: B4 E5 A4 D5 G4 C5 F4. The bass is two
    // octaves... a double step of seven lower.
    const SHARPS: [i32; 7] = [45, 42, 46, 43, 40, 44, 41];
    const FLATS: [i32; 7] = [41, 44, 40, 43, 39, 42, 38];
    let n = fifths.unsigned_abs().min(7) as usize;
    let base = if fifths >= 0 { &SHARPS } else { &FLATS };
    let drop = if staff == Staff::Bass { 14 } else { 0 };
    base[..n].iter().map(|s| s - drop).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(start: f32, len: f32, pitch: u8) -> Note {
        Note {
            start,
            len,
            pitch,
            vel: 90,
            ..Default::default()
        }
    }

    fn written(notes: &[Note]) -> Vec<(f32, f32, i32)> {
        layout(notes, &[0.0, 4.0], 0)
            .iter()
            .filter_map(|i| match i {
                Item::Note(n) => Some((n.at, n.value, n.step)),
                Item::Rest(_) => None,
            })
            .collect()
    }

    #[test]
    fn interpretation_writes_a_short_key_press_as_its_value() {
        let mut n = note(0.0, 0.9, 60);
        assert_eq!(written(&[n]), [(0.0, 1.0, 35)]);
        n.score.interpretation = Forced::Down;
        assert_eq!(written(&[n]), [(0.0, 1.0, 35)], "0.9 is nearest a quarter");
        n.len = 0.8;
        assert_eq!(written(&[n]), [(0.0, 0.75, 35)]);
        // Forced, a staccato note fills its beat, but not past the next note.
        let mut short = note(0.0, 0.3, 60);
        short.score.interpretation = Forced::Up;
        assert_eq!(written(&[short])[0].1, 0.5);
        short.len = 1.2;
        assert_eq!(written(&[short])[0].1, 2.0);
        let held = written(&[short, note(1.5, 1.0, 64)]);
        assert_eq!(held[0].1, 1.5);
    }

    #[test]
    fn syncopation_shows_or_hides_the_beats_under_an_off_beat_note() {
        // A half note from the "and" of beat 2.
        let mut n = note(1.5, 2.0, 60);
        let values = |n: Note| written(&[n]).iter().map(|x| x.1).collect::<Vec<_>>();
        assert_eq!(values(n), [0.5, 1.5], "beat 3 shows");
        n.score.syncopation = Forced::Up;
        assert_eq!(values(n), [2.0]);
        n.score.syncopation = Forced::Down;
        assert_eq!(values(n), [0.5, 1.0, 0.5], "every beat shows");
    }

    #[test]
    fn the_enharmonic_name_is_the_one_asked_for() {
        let mut n = note(0.0, 1.0, 61);
        assert_eq!(written(&[n])[0].2, 35, "C sharp");
        n.score.spelling = Enharmonic::Flat;
        assert_eq!(written(&[n])[0].2, 36, "D flat");
        let mut c = note(0.0, 1.0, 60);
        c.score.spelling = Enharmonic::Sharp;
        assert_eq!(written(&[c])[0].2, 34, "B sharp, an octave letter down");
        let mut d = note(0.0, 1.0, 62);
        d.score.spelling = Enharmonic::Sharp;
        assert_eq!(written(&[d])[0].2, 36, "D has no sharp name");
    }
}
