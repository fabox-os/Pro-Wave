//! Logic Pro's Automation Select and Automation Curve tools on the lanes over the tracks: the
//! first selects the points in a stretch of time, to move or delete them together; the second
//! bends the stretch between two points by dragging it.
use crate::automation::{frac_of, value_of};
use crate::model::{AutoPoint, AutoTarget};

/// The tool the lanes are edited with.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub enum LaneTool {
    /// Add, move and remove single points.
    #[default]
    Pointer,
    Select,
    Curve,
}

/// Which lane: a track's, or one of its regions'.
pub type LaneId = (usize, Option<usize>);

#[derive(Default)]
pub struct State {
    /// The lane and the beats of it (from, to) that are selected.
    pub range: Option<(LaneId, f64, f64)>,
    pub drag: Option<(LaneId, Drag)>,
}

pub enum Drag {
    /// Bending the stretch that starts at this point.
    Bend(usize),
    /// Sweeping out a selection from this beat.
    Sweep(f64),
    /// Moving the selected points: where the pointer started, and the points and range then.
    Move {
        from: (f64, f32),
        was: Vec<AutoPoint>,
        range: (f64, f64),
    },
}

/// The curve that puts a stretch `share` of the way to its end value `t` of the way through
/// its time (the inverse of the engine's bend).
pub fn bend_for(t: f64, share: f64) -> f32 {
    let t = t.clamp(0.05, 0.95);
    let share = share.clamp(0.001, 0.999);
    let curve = if share < t {
        (share.ln() / t.ln() - 1.0) / 4.0
    } else {
        -((1.0 - share).ln() / (1.0 - t).ln() - 1.0) / 4.0
    };
    curve.clamp(-1.0, 1.0) as f32
}

/// The points inside the range, moved `beats` along and `up` of the lane's height, without
/// passing the points outside it.
pub fn moved(
    was: &[AutoPoint],
    (from, to): (f64, f64),
    target: AutoTarget,
    beats: f64,
    up: f32,
) -> (Vec<AutoPoint>, f64) {
    let inside = |p: &AutoPoint| p.beat >= from && p.beat <= to;
    let first = was.iter().position(inside);
    let last = was.iter().rposition(inside);
    let (Some(first), Some(last)) = (first, last) else {
        return (was.to_vec(), 0.0);
    };
    let low = first.checked_sub(1).map_or(0.0, |i| was[i].beat);
    let high = was.get(last + 1).map_or(f64::MAX, |p| p.beat);
    let lo = low - was[first].beat;
    let by = beats.clamp(lo.min(0.0), (high - was[last].beat).max(0.0));
    let mut new = was.to_vec();
    for point in &mut new[first..=last] {
        point.beat += by;
        point.value = value_of(target, frac_of(target, point.value) + up);
    }
    (new, by)
}

impl State {
    /// Selects the beats `from..=to` of `lane`, or nothing.
    pub fn set_range(&mut self, range: Option<(LaneId, f64, f64)>) {
        self.range = range;
    }

    pub fn range(&self) -> Option<(LaneId, f64, f64)> {
        self.range
    }

    /// The Delete key with a selection in `lane`: the selection goes. Returns the lane's points
    /// when it took some away.
    pub fn delete(&mut self, points: &[AutoPoint]) -> Option<Vec<AutoPoint>> {
        let (_, from, to) = self.range.take()?;
        let kept: Vec<_> = points
            .iter()
            .filter(|p| p.beat < from || p.beat > to)
            .copied()
            .collect();
        (kept.len() != points.len()).then_some(kept)
    }

    /// A click without a drag: the Select tool selects nothing.
    pub fn click(&mut self, tool: LaneTool) {
        if tool == LaneTool::Select {
            self.range = None;
        }
    }

    /// A drag with `tool` begins at `beat` and `value` of `lane`: it bends the stretch there,
    /// moves the selection when it starts in it, or sweeps a new one.
    pub fn begin(
        &mut self,
        tool: LaneTool,
        lane: LaneId,
        target: AutoTarget,
        points: &[AutoPoint],
        (beat, value): (f64, f32),
    ) {
        let drag = match tool {
            LaneTool::Curve => {
                let Some(i) = points.partition_point(|p| p.beat <= beat).checked_sub(1) else {
                    return;
                };
                (i + 1 < points.len()).then_some(Drag::Bend(i))
            }
            LaneTool::Select => match self.range {
                Some((id, from, to)) if id == lane && beat >= from && beat <= to => {
                    Some(Drag::Move {
                        from: (beat, frac_of(target, value)),
                        was: points.to_vec(),
                        range: (from, to),
                    })
                }
                _ => Some(Drag::Sweep(beat)),
            },
            LaneTool::Pointer => None,
        };
        self.drag = drag.map(|d| (lane, d));
    }

    /// The pointer of the drag on `lane` is at `beat` and `value`. Returns the lane's points
    /// when they changed.
    pub fn drag_to(
        &mut self,
        lane: LaneId,
        target: AutoTarget,
        points: &[AutoPoint],
        (beat, value): (f64, f32),
    ) -> Option<Vec<AutoPoint>> {
        let (id, drag) = self.drag.as_ref()?;
        if *id != lane {
            return None;
        }
        match drag {
            Drag::Sweep(from) => {
                self.range = Some((lane, from.min(beat), from.max(beat)));
                None
            }
            Drag::Move { from, was, range } => {
                let up = frac_of(target, value) - from.1;
                let (new, by) = moved(was, *range, target, beat - from.0, up);
                self.range = Some((lane, range.0 + by, range.1 + by));
                Some(new)
            }
            Drag::Bend(i) => {
                let (a, b) = (points.get(*i)?, points.get(i + 1)?);
                let (a0, b0) = (frac_of(target, a.value), frac_of(target, b.value));
                if (b0 - a0).abs() <= 1e-4 || b.beat <= a.beat {
                    return None;
                }
                let t = (beat - a.beat) / (b.beat - a.beat);
                let share = (frac_of(target, value) - a0) / (b0 - a0);
                let mut new = points.to_vec();
                new[*i].curve = bend_for(t, f64::from(share));
                new[*i].handles = None;
                Some(new)
            }
        }
    }

    /// The drag is over.
    pub fn end(&mut self) {
        self.drag = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn point(beat: f64, value: f32) -> AutoPoint {
        AutoPoint::new(beat, value)
    }

    #[test]
    fn the_bend_puts_the_curve_through_the_pointer() {
        for (t, share) in [(0.5, 0.2), (0.5, 0.8), (0.3, 0.1), (0.7, 0.9)] {
            let mut a = point(0.0, 0.0);
            a.curve = bend_for(t, share);
            let got = a.shape(t as f32);
            assert!((got - share as f32).abs() < 0.01, "{t} {share} {got}");
        }
        assert!(bend_for(0.5, 0.5).abs() < 1e-6);
    }

    #[test]
    fn selected_points_move_together_and_stop_at_their_neighbours() {
        let was = [
            point(0.0, -1.0),
            point(2.0, 0.0),
            point(3.0, 0.5),
            point(6.0, 1.0),
        ];
        let (new, by) = moved(&was, (1.0, 4.0), AutoTarget::Pan, 1.0, 0.25);
        assert_eq!(by, 1.0);
        assert_eq!((new[1].beat, new[2].beat), (3.0, 4.0));
        assert_eq!((new[1].value, new[2].value), (0.5, 1.0));
        assert_eq!((new[0], new[3]), (was[0], was[3]));
        assert_eq!(moved(&was, (1.0, 4.0), AutoTarget::Pan, 10.0, 0.0).1, 3.0);
        assert_eq!(moved(&was, (1.0, 4.0), AutoTarget::Pan, -10.0, 0.0).1, -2.0);
    }
}
