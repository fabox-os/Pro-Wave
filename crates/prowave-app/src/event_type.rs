//! Typing a value into the Event list (Logic: double-click it): positions as "bar beat
//! division tick", lengths the same counted from zero, note names or numbers. With several
//! events selected, the others move by as much as the one typed into.
use egui::{Key, Rect, Ui};

use crate::event_edit::{self, At, Column};
use crate::model::{Project, NOTE_CHANNEL, PROGRAM_CHANGE};

const TICKS: f64 = 960.0;

/// The value being typed.
pub struct Typing {
    pub at: At,
    pub column: Column,
    pub text: String,
    /// The field has not been drawn yet.
    fresh: bool,
}

impl Typing {
    pub fn new(at: At, column: Column, text: String) -> Self {
        Self {
            at,
            column,
            text,
            fresh: true,
        }
    }
}

/// The numbers of "1 2 3 4", separated by spaces, dots or colons.
fn numbers(text: &str) -> Option<Vec<i64>> {
    let parts: Vec<i64> = text
        .split(|c: char| c.is_whitespace() || c == '.' || c == ':')
        .filter(|t| !t.is_empty())
        .map(|t| t.parse().ok().filter(|v| (0..=1_000_000).contains(v)))
        .collect::<Option<_>>()?;
    (!parts.is_empty() && parts.len() <= 4).then_some(parts)
}

/// "bar beat division tick" (each counted from one, the later ones may be left out) in beats
/// from the song's start.
pub fn parse_position(p: &Project, text: &str) -> Option<f64> {
    let v = numbers(text)?;
    let from_one = |i: usize| (v.get(i).copied().unwrap_or(1) - 1).max(0) as f64;
    let bar = v[0].clamp(1, 100_000) - 1;
    Some(p.bar_to_beats(bar as f64) + from_one(1) + from_one(2) / 4.0 + from_one(3) / TICKS)
}

/// "bars beats divisions ticks", counted from zero, in beats; `bar` is the length of a bar.
pub fn parse_length(text: &str, bar: f64) -> Option<f64> {
    let v = numbers(text)?;
    let part = |i: usize| v.get(i).copied().unwrap_or(0) as f64;
    let len = part(0) * bar + part(1) + part(2) / 4.0 + part(3) / TICKS;
    (len > 0.0).then_some(len)
}

/// A pitch as a number or as Logic names it (C3 is 60).
pub fn parse_note(text: &str) -> Option<u8> {
    let text = text.trim();
    if let Ok(n) = text.parse::<u8>() {
        return (n < 128).then_some(n);
    }
    let mut chars = text.chars();
    let step = match chars.next()?.to_ascii_uppercase() {
        'C' => 0,
        'D' => 2,
        'E' => 4,
        'F' => 5,
        'G' => 7,
        'A' => 9,
        'B' => 11,
        _ => return None,
    };
    let rest = chars.as_str();
    let (alter, rest) = match rest.strip_prefix('#') {
        Some(r) => (1, r),
        None => match rest.strip_prefix('b') {
            Some(r) => (-1, r),
            None => (0, rest),
        },
    };
    let octave: i32 = rest.trim().parse().ok().filter(|o| (-2..=8).contains(o))?;
    u8::try_from((octave + 2) * 12 + step + alter)
        .ok()
        .filter(|n| *n < 128)
}

/// What the typed text means for the event's column, as [`event_edit::value`] reads it.
/// `end_positions`: the Length column shows where events end.
fn meaning(p: &Project, at: At, column: Column, text: &str, end_positions: bool) -> Option<f64> {
    let ((t, r), source) = at;
    let region = p.tracks.get(t)?.regions.get(r)?;
    let origin = p.region_start_beats(region);
    let start = event_edit::value(region, source, Column::Position)?;
    let control = match source {
        event_edit::Source::Control(first, _) => region.controls.get(first).map(|c| c.num),
        event_edit::Source::Note(_) => None,
    };
    let whole = || text.trim().parse::<i64>().ok().map(|v| v as f64);
    match column {
        Column::Position => Some((parse_position(p, text)? - origin).max(0.0)),
        Column::Length if end_positions => {
            let len = parse_position(p, text)? - origin - start;
            (len > 0.0).then_some(len)
        }
        Column::Length => parse_length(text, p.bar_len_at(origin + start)),
        // Channels and programs are counted from one on screen.
        Column::Channel => Some(whole()? - 1.0),
        Column::Val if matches!(control, Some(NOTE_CHANNEL | PROGRAM_CHANGE)) => {
            Some(whole()? - 1.0)
        }
        Column::Val => whole(),
        Column::Num => parse_note(text).map(f64::from),
    }
}

/// Sets the typed value on the event it was typed into, and moves the other selected events
/// by the same amount. Returns true if anything changed.
pub fn commit(p: &mut Project, typing: &Typing, selected: &[At], end_positions: bool) -> bool {
    let Some(to) = meaning(p, typing.at, typing.column, &typing.text, end_positions) else {
        return false;
    };
    let ((t, r), source) = typing.at;
    let Some(before) = p
        .tracks
        .get(t)
        .and_then(|t| t.regions.get(r))
        .and_then(|r| event_edit::value(r, source, typing.column))
    else {
        return false;
    };
    let delta = to - before;
    let mut changed = false;
    let others = selected.iter().filter(|a| **a != typing.at).copied();
    for ((t, r), source) in std::iter::once(typing.at).chain(others) {
        let Some(region) = p.tracks.get_mut(t).and_then(|t| t.regions.get_mut(r)) else {
            continue;
        };
        if let Some(now) = event_edit::value(region, source, typing.column) {
            changed |= event_edit::set(region, source, typing.column, now + delta);
        }
    }
    changed
}

/// The text field over the cell. Returns false when typing is over: Enter or a click elsewhere
/// commits, Esc leaves the value.
pub fn field(
    ui: &mut Ui,
    p: &mut Project,
    typing: &mut Typing,
    cell: Rect,
    selected: &[At],
    end_positions: bool,
) -> bool {
    let id = egui::Id::unique(("event_list", "typing"));
    let edit = egui::TextEdit::singleline(&mut typing.text)
        .id(id)
        .font(egui::FontId::monospace(11.0))
        .char_limit(32)
        .desired_width(cell.width());
    let resp = ui.put(cell, edit);
    if std::mem::take(&mut typing.fresh) {
        resp.request_focus();
        return true;
    }
    if ui.input(|i| i.key_pressed(Key::Escape)) {
        return false;
    }
    if resp.lost_focus() {
        if commit(p, typing, selected, end_positions) {
            p.song_rev += 1;
        }
        return false;
    }
    resp.has_focus()
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::event_edit::Source;

    #[test]
    fn positions_lengths_and_notes_are_read() {
        let p = Project::demo();
        assert_eq!(parse_position(&p, "1 1 1 1"), Some(0.0));
        assert_eq!(parse_position(&p, "3"), Some(8.0));
        assert_eq!(parse_position(&p, "2.3.2.481"), Some(6.75));
        assert_eq!(parse_position(&p, "two"), None);
        assert_eq!(parse_position(&p, "1 2 3 4 5"), None);
        assert_eq!(parse_length("1 1", 4.0), Some(5.0));
        assert_eq!(parse_length("0 0 1", 4.0), Some(0.25));
        assert_eq!(parse_length("0", 4.0), None);
        for (text, pitch) in [("60", 60), ("C3", 60), ("d#3", 63), ("Bb2", 58), ("C-2", 0)] {
            assert_eq!(parse_note(text), Some(pitch), "{text}");
        }
        for wrong in ["", "H3", "C", "200", "C99", "Cb-2"] {
            assert_eq!(parse_note(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn a_typed_value_moves_the_other_selected_events_as_much() {
        let mut p = Project::demo();
        let r = &mut p.tracks[0].regions[0];
        r.notes.truncate(2);
        (r.notes[0].vel, r.notes[1].vel) = (100, 60);
        let at = |i| ((0, 0), Source::Note(i));
        let selected = [at(0), at(1)];
        let typed = |column, text: &str| Typing::new(at(0), column, text.to_string());
        assert!(commit(&mut p, &typed(Column::Val, "90"), &selected, false));
        let vels: Vec<u8> = p.tracks[0].regions[0].notes.iter().map(|n| n.vel).collect();
        assert_eq!(vels, [90, 50]);
        assert!(commit(&mut p, &typed(Column::Num, "C3"), &[], false));
        assert_eq!(p.tracks[0].regions[0].notes[0].pitch, 60);
        assert!(commit(&mut p, &typed(Column::Channel, "3"), &[], false));
        assert_eq!(p.tracks[0].regions[0].notes[0].chan, 2);
        assert!(commit(&mut p, &typed(Column::Length, "0 2"), &[], false));
        assert_eq!(p.tracks[0].regions[0].notes[0].len, 2.0);
        assert!(commit(&mut p, &typed(Column::Position, "1 4"), &[], false));
        assert_eq!(p.tracks[0].regions[0].notes[0].start, 3.0);
        // Shown as an end position, the same column takes one.
        assert!(commit(&mut p, &typed(Column::Length, "2"), &[], true));
        assert_eq!(p.tracks[0].regions[0].notes[0].len, 1.0);
        assert!(!commit(&mut p, &typed(Column::Val, "loud"), &[], false));
    }
}
