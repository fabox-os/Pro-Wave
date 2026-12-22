//! The Piano Roll's editing functions that work on a region's notes and controller events:
//! Q-Flam, Note Repeat, the Brush, Time Handles and MIDI Draw. No UI.
use crate::model::{Control, Note, PITCH_BEND};

/// Most notes one Note Repeat or brush stroke adds.
pub const MAX_ADDED: usize = 4096;
/// Most controller events a region is drawn up to.
pub const MAX_CONTROLS: usize = 100_000;
/// Shortest note an edit leaves, in beats.
const MIN_LEN: f32 = 1.0 / 64.0;
/// Notes starting within this many beats of each other make a chord.
const CHORD_WINDOW: f32 = 1.0 / 32.0;

/// Spreads the selected chords: each note of a chord starts `amount` beats after the one below
/// it (Logic's Q-Flam). A negative amount rolls downwards. The ends stay where they were.
pub fn flam(notes: &mut [Note], sel: &[usize], amount: f32) {
    if amount == 0.0 || !amount.is_finite() {
        return;
    }
    let mut order: Vec<usize> = sel.iter().copied().filter(|&i| i < notes.len()).collect();
    order.sort_by(|&a, &b| notes[a].start.total_cmp(&notes[b].start));
    let mut chord: Vec<usize> = Vec::new();
    let mut chords: Vec<Vec<usize>> = Vec::new();
    for i in order {
        if let Some(&first) = chord.first() {
            if notes[i].start - notes[first].start > CHORD_WINDOW {
                chords.push(std::mem::take(&mut chord));
            }
        }
        chord.push(i);
    }
    chords.push(chord);
    for mut chord in chords.into_iter().filter(|c| c.len() > 1) {
        chord.sort_by_key(|&i| notes[i].pitch);
        if amount < 0.0 {
            chord.reverse();
        }
        let start = chord
            .iter()
            .map(|&i| notes[i].start)
            .fold(f32::MAX, f32::min);
        for (place, i) in chord.into_iter().enumerate() {
            let end = notes[i].start + notes[i].len;
            notes[i].start = start + place as f32 * amount.abs();
            notes[i].len = (end - notes[i].start).max(MIN_LEN);
        }
    }
}

/// Cuts each selected note into repeats of length `rate` that fill it (Note Repeat). Returns
/// the indices of all the repeats.
pub fn note_repeat(notes: &mut Vec<Note>, sel: &[usize], rate: f32) -> Vec<usize> {
    let mut out = Vec::new();
    if rate.is_nan() || rate < MIN_LEN {
        return sel.to_vec();
    }
    let mut added = 0;
    for &i in sel {
        let Some(&n) = notes.get(i) else { continue };
        let end = n.start + n.len;
        notes[i].len = n.len.min(rate);
        out.push(i);
        let mut k = 1;
        while added < MAX_ADDED {
            let start = n.start + k as f32 * rate;
            if start >= end - MIN_LEN * 0.5 {
                break;
            }
            notes.push(Note {
                start,
                len: rate.min(end - start),
                ..n
            });
            out.push(notes.len() - 1);
            added += 1;
            k += 1;
        }
    }
    out
}

/// The Brush tool: a note of length `step` on `pitch` in every grid cell from beat `from` to
/// beat `to` (either way round) that has none yet. Returns how many were added.
pub fn brush(notes: &mut Vec<Note>, pitch: u8, from: f32, to: f32, step: f32, vel: u8) -> usize {
    if step.is_nan() || step < MIN_LEN || !from.is_finite() || !to.is_finite() {
        return 0;
    }
    let first = (from.min(to).max(0.0) / step).floor() as i64;
    let last = (from.max(to).max(0.0) / step).floor() as i64;
    let mut added = 0;
    for cell in first..=last {
        if added >= MAX_ADDED {
            break;
        }
        let start = cell as f32 * step;
        let taken = notes.iter().any(|n| {
            n.pitch == pitch && n.start < start + step - 1e-4 && n.start + n.len > start + 1e-4
        });
        if !taken {
            notes.push(Note {
                start,
                len: step,
                pitch,
                vel,
                ..Note::default()
            });
            added += 1;
        }
    }
    added
}

/// Time Handles: places the notes of `orig` (index, start, length before the drag) so that
/// time `t` becomes `anchor + (t - anchor) * factor + shift`.
pub fn stretch(
    notes: &mut [Note],
    orig: &[(usize, f32, f32)],
    anchor: f32,
    factor: f32,
    shift: f32,
) {
    if !(anchor.is_finite() && factor.is_finite() && shift.is_finite()) {
        return;
    }
    let factor = factor.max(MIN_LEN);
    for &(i, start, len) in orig {
        if let Some(n) = notes.get_mut(i) {
            n.start = (anchor + (start - anchor) * factor + shift).max(0.0);
            n.len = (len * factor).max(MIN_LEN);
        }
    }
}

/// The largest value of events of kind `num`.
pub fn most(num: u8) -> u16 {
    if num == PITCH_BEND {
        16383
    } else {
        127
    }
}

/// Removes the events of kind `num` on the track's own channel from beat `from` to `to`.
pub fn erase_controls(controls: &mut Vec<Control>, num: u8, from: f32, to: f32) -> bool {
    let (from, to) = (from.min(to), from.max(to));
    let before = controls.len();
    controls.retain(|c| {
        !(c.num == num && c.chan == 0 && c.start >= from - 1e-4 && c.start <= to + 1e-4)
    });
    controls.len() != before
}

/// MIDI Draw: replaces the events of kind `num` between two points with a straight line of
/// events, one every `step` beats, then keeps the events in time order.
pub fn draw_controls(
    controls: &mut Vec<Control>,
    num: u8,
    a: (f32, u16),
    b: (f32, u16),
    step: f32,
) {
    if step.is_nan() || step <= 0.0 || !a.0.is_finite() || !b.0.is_finite() {
        return;
    }
    let (a, b) = if a.0 <= b.0 { (a, b) } else { (b, a) };
    let cell = |beat: f32| (beat.max(0.0) / step).floor() as i64;
    let (first, last) = (cell(a.0), cell(b.0));
    erase_controls(
        controls,
        num,
        first as f32 * step,
        (last + 1) as f32 * step - 1e-3,
    );
    let span = (last - first).max(1) as f32;
    let mut previous = None;
    for k in first..=last {
        if controls.len() >= MAX_CONTROLS {
            break;
        }
        let t = (k - first) as f32 / span;
        // A click in one cell takes the value under the pointer.
        let value = if first == last {
            b.1
        } else {
            (f32::from(a.1) + (f32::from(b.1) - f32::from(a.1)) * t).round() as u16
        }
        .min(most(num));
        if previous != Some(value) || k == last {
            controls.push(Control {
                start: k as f32 * step,
                num,
                val: value,
                chan: 0,
            });
            previous = Some(value);
        }
    }
    controls.sort_by(|a, b| a.start.total_cmp(&b.start));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(start: f32, len: f32, pitch: u8) -> Note {
        Note {
            start,
            len,
            pitch,
            vel: 100,
            ..Note::default()
        }
    }

    #[test]
    fn flam_rolls_each_chord_and_keeps_the_ends() {
        let mut n = vec![
            note(0.0, 1.0, 67),
            note(0.0, 1.0, 60),
            note(0.0, 1.0, 64),
            note(2.0, 1.0, 60),
        ];
        flam(&mut n, &[0, 1, 2, 3], 0.05);
        assert_eq!(n[1].start, 0.0);
        assert_eq!(n[2].start, 0.05);
        assert_eq!(n[0].start, 0.1);
        assert!((n[0].start + n[0].len - 1.0).abs() < 1e-6);
        assert_eq!(n[3].start, 2.0, "a single note is no chord");
        let mut n = vec![note(0.0, 1.0, 67), note(0.0, 1.0, 60)];
        flam(&mut n, &[0, 1], -0.05);
        assert_eq!(n[0].start, 0.0, "a negative flam starts at the top");
        assert_eq!(n[1].start, 0.05);
    }

    #[test]
    fn note_repeat_fills_each_note() {
        let mut n = vec![note(1.0, 1.0, 36), note(4.0, 0.25, 38)];
        let sel = note_repeat(&mut n, &[0], 0.25);
        assert_eq!(sel.len(), 4);
        let starts: Vec<f32> = sel.iter().map(|&i| n[i].start).collect();
        assert_eq!(starts, [1.0, 1.25, 1.5, 1.75]);
        assert!(sel.iter().all(|&i| n[i].len == 0.25 && n[i].pitch == 36));
        assert_eq!(n[1].start, 4.0, "unselected notes stay");
        let mut n = vec![note(0.0, 1e6, 36)];
        assert_eq!(note_repeat(&mut n, &[0], 0.0625).len(), MAX_ADDED + 1);
    }

    #[test]
    fn the_brush_paints_empty_cells_only() {
        let mut n = vec![note(0.5, 0.25, 60)];
        assert_eq!(brush(&mut n, 60, 1.1, 0.0, 0.25, 90), 4);
        let mut starts: Vec<f32> = n.iter().map(|n| n.start).collect();
        starts.sort_by(f32::total_cmp);
        assert_eq!(starts, [0.0, 0.25, 0.5, 0.75, 1.0]);
        assert_eq!(brush(&mut n, 60, 0.0, 1.1, 0.25, 90), 0);
        assert_eq!(brush(&mut n, 61, f32::NAN, 1.0, 0.25, 90), 0);
    }

    #[test]
    fn time_handles_stretch_about_an_anchor() {
        let mut n = vec![note(1.0, 0.5, 60), note(2.0, 0.5, 62)];
        let orig = [(0, 1.0, 0.5), (1, 2.0, 0.5)];
        stretch(&mut n, &orig, 1.0, 2.0, 0.0);
        assert_eq!((n[0].start, n[0].len), (1.0, 1.0));
        assert_eq!((n[1].start, n[1].len), (3.0, 1.0));
        stretch(&mut n, &orig, 1.0, 1.0, -0.5);
        assert_eq!((n[0].start, n[1].start), (0.5, 1.5));
    }

    #[test]
    fn drawing_replaces_what_was_there_with_a_line() {
        let c = |start, num, val| Control {
            start,
            num,
            val,
            chan: 0,
        };
        let mut v = vec![c(0.5, 1, 100), c(0.5, 11, 5), c(3.0, 1, 7)];
        draw_controls(&mut v, 1, (1.0, 90), (0.0, 0), 0.25);
        let mod_wheel: Vec<(f32, u16)> = v
            .iter()
            .filter(|c| c.num == 1)
            .map(|c| (c.start, c.val))
            .collect();
        assert_eq!(
            mod_wheel,
            [
                (0.0, 0),
                (0.25, 23),
                (0.5, 45),
                (0.75, 68),
                (1.0, 90),
                (3.0, 7)
            ]
        );
        assert!(v.iter().any(|c| c.num == 11), "other controllers stay");
        draw_controls(&mut v, PITCH_BEND, (0.0, 60000), (0.0, 60000), 0.25);
        assert!(v.iter().any(|c| c.num == PITCH_BEND && c.val == 16383));
        assert!(erase_controls(&mut v, 1, 0.0, 2.0));
        assert_eq!(v.iter().filter(|c| c.num == 1).count(), 1);
    }
}
