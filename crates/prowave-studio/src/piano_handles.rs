//! Time Handles (Logic Pro): a bar over the selected notes whose ends stretch or squeeze them
//! in time and whose middle moves them.
use crate::model::Note;
use crate::piano_ops;
use crate::piano_roll::Area;
use crate::tracks_area::snap_to;

/// The width of the two end handles.
const HANDLE_W: f32 = 9.0;
/// The parts, the one drawn on top first: what a press takes.
const ON_TOP: [Part; 3] = [Part::End, Part::Start, Part::Body];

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

/// Where `part` of the handles is in `strip`, when the selection runs from `x0` to `x1`.
pub fn part_area(strip: Area, (x0, x1): (f32, f32), part: Part) -> Area {
    let (left, width) = match part {
        Part::Start => (x0 - HANDLE_W / 2.0, HANDLE_W),
        Part::End => (x1 - HANDLE_W / 2.0, HANDLE_W),
        Part::Body => (x0 + HANDLE_W / 2.0, (x1 - x0 - HANDLE_W).max(0.0)),
    };
    Area::new(left, strip.y + 2.0, width, strip.h - 4.0)
}

/// The part under a point of the strip.
pub fn part_at(strip: Area, ends: (f32, f32), (x, y): (f32, f32)) -> Option<Part> {
    if !strip.contains(x, y) {
        return None;
    }
    ON_TOP
        .into_iter()
        .find(|&part| part_area(strip, ends, part).contains(x, y))
}

impl Handles {
    /// A drag of `part` begins at beat `at`.
    pub fn begin(&mut self, notes: &[Note], sel: &[usize], part: Part, at: f32) {
        let orig = sel
            .iter()
            .filter_map(|&i| notes.get(i).map(|n| (i, n.start, n.len)))
            .collect();
        self.drag = Some((part, orig, at));
    }

    /// The pointer of the drag is at beat `at`. Returns whether the notes were placed.
    pub fn drag_to(&self, notes: &mut [Note], at: f32, step: f32) -> bool {
        let Some((part, orig, grabbed)) = &self.drag else {
            return false;
        };
        apply(notes, *part, orig, *grabbed, at, step);
        true
    }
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
    fn the_ends_lie_over_the_middle() {
        let strip = Area::new(0.0, 20.0, 300.0, 18.0);
        let at = |x, y| part_at(strip, (50.0, 150.0), (x, y));
        assert_eq!(at(50.0, 30.0), Some(Part::Start));
        assert_eq!(at(150.0, 30.0), Some(Part::End));
        assert_eq!(at(100.0, 30.0), Some(Part::Body));
        assert_eq!(at(100.0, 21.0), None, "above the handles");
        assert_eq!(at(170.0, 30.0), None);
        assert_eq!(part_at(strip, (80.0, 86.0), (83.0, 30.0)), Some(Part::End));
    }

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
