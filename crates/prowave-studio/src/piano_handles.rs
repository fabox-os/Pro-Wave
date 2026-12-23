//! Time Handles (Logic Pro): a bar over the selected notes whose ends stretch or squeeze them
//! in time and whose middle moves them.
use crate::model::Note;
use crate::tracks_area::snap_to;

use crate::piano_ops;
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Part {
    Start,
    Body,
    End,
}

/// A selected note as it was when a drag began: its index, start and length.
type Before = (usize, f32, f32);

/// A drag of the handles: the selected notes as they were, their span, and where it began.
#[derive(Default)]
pub struct Handles {
    pub drag: Option<(Part, Vec<Before>, f32)>,
}

/// The beats from the first selected note's start to the last one's end.
pub fn span(notes: &[Note], sel: &[usize]) -> Option<(f32, f32)> {
    let mut out: Option<(f32, f32)> = None;
    for n in sel.iter().filter_map(|&i| notes.get(i)) {
        let (a, b) = out.unwrap_or((n.start, n.start + n.len));
        out = Some((a.min(n.start), b.max(n.start + n.len)));
    }
    out.filter(|(a, b)| b > a)
}

/// Stretches or moves the notes of a drag so that the grabbed point is at beat `at`.
pub fn apply(notes: &mut [Note], part: Part, orig: &[Before], grabbed: f32, at: f32, step: f32) {
    let t0 = orig.iter().map(|o| o.1).fold(f32::MAX, f32::min);
    let t1 = orig.iter().map(|o| o.1 + o.2).fold(f32::MIN, f32::max);
    let delta = at - grabbed;
    let snap = |b: f32| snap_to(f64::from(b), f64::from(step)) as f32;
    match part {
        Part::Body => piano_ops::stretch(notes, orig, t0, 1.0, snap(delta).max(-t0)),
        Part::End => {
            let end = snap(t1 + delta).max(t0 + step);
            piano_ops::stretch(notes, orig, t0, (end - t0) / (t1 - t0), 0.0);
        }
        Part::Start => {
            let start = snap(t0 + delta).clamp(0.0, t1 - step.min(t1));
            piano_ops::stretch(notes, orig, t1, (t1 - start) / (t1 - t0), 0.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ends_stretch_and_the_middle_moves() {
        let note = |start| Note {
            start,
            len: 1.0,
            pitch: 60,
            vel: 90,
            ..Note::default()
        };
        let orig = [(0, 2.0, 1.0), (1, 3.0, 1.0)];
        let mut n = vec![note(2.0), note(3.0)];
        assert_eq!(span(&n, &[0, 1]), Some((2.0, 4.0)));
        apply(&mut n, Part::End, &orig, 4.0, 6.0, 0.25);
        assert_eq!((n[0].start, n[0].len, n[1].start), (2.0, 2.0, 4.0));
        apply(&mut n, Part::Start, &orig, 2.0, 3.0, 0.25);
        assert_eq!((n[0].start, n[0].len, n[1].start), (3.0, 0.5, 3.5));
        apply(&mut n, Part::Body, &orig, 3.0, 4.1, 0.25);
        assert_eq!((n[0].start, n[1].start), (3.0, 4.0));
        apply(&mut n, Part::Body, &orig, 3.0, -9.0, 0.25);
        assert_eq!(n[0].start, 0.0, "not before the region");
    }
}
