//! The Automation editor (Mix > Show Automation, a strip's Automation menu): the lanes of one
//! track, one at a time, where points are added, moved and removed and the stretches between
//! them bent, by one handle or by two Bezier handles.
use crate::automation::{frac_of, lane_label, value_of, value_text, AutoEditor, Drag};
use crate::automation_bezier as bezier;
use crate::model::{AutoPoint, AutoTarget, Project, Track};
use prowave_engine::curve_shape;

/// How far a click can be from a point and still be on it, in points.
pub const GRAB: f32 = 8.0;
/// Samples along a bent stretch.
const CURVE_STEPS: u32 = 32;

/// The bend that puts the value at the middle of a stretch at `f` of the way from the first
/// value to the second (the inverse of what [`curve_shape`] does at 0.5).
pub fn curve_from_fraction(f: f32) -> f32 {
    let f = f.clamp(0.02, 0.98);
    let ln_half = 0.5f32.ln();
    if (f - 0.5).abs() < 1e-3 {
        0.0
    } else if f < 0.5 {
        ((f.ln() / ln_half - 1.0) / 4.0).clamp(0.0, 1.0)
    } else {
        (-((1.0 - f).ln() / ln_half - 1.0) / 4.0).clamp(-1.0, 0.0)
    }
}

impl AutoEditor {
    /// Chooses the beats to show the first time the window opens.
    pub fn open_range(&mut self, p: &Project) {
        if self.span <= 0.0 {
            let end = p
                .tracks
                .iter()
                .flat_map(|t| &t.regions)
                .map(|r| p.region_end_beats(r))
                .fold(16.0f64, f64::max);
            self.from = 0.0;
            self.span = end.max(8.0);
        }
    }

    pub fn zoom_out(&mut self) {
        self.span = (self.span * 2.0).min(4096.0);
    }

    pub fn zoom_in(&mut self) {
        self.span = (self.span / 2.0).max(1.0);
    }

    pub fn back(&mut self) {
        self.from = (self.from - self.span / 2.0).max(0.0);
    }

    pub fn forward(&mut self) {
        self.from += self.span / 2.0;
    }

    /// Closes the window.
    pub fn close(&mut self) {
        self.track = None;
        self.drag = None;
    }
}

/// The lane the editor of track `t` shows: its own choice, or the fader's when that is of an
/// effect that is not there any more.
pub fn shown_target(t: &Track) -> AutoTarget {
    let target = t.auto.shown;
    if lane_label(t, target) == "?" {
        AutoTarget::Volume
    } else {
        target
    }
}

/// What the editor's Parameter list offers for track `t`.
pub fn targets(t: &Track) -> Vec<AutoTarget> {
    let mut choices = crate::automation::of_the_strip(t);
    for (slot, ins) in t.inserts.iter().enumerate() {
        // A lane names its parameter in one byte: a hosted plug-in's first 256 can be
        // automated.
        let count = if ins.hosted != 0 {
            crate::hosted_plugins::param_count(ins.hosted).min(256)
        } else {
            ins.kind.params().len()
        };
        for k in 0..count {
            choices.push(AutoTarget::Fx {
                slot: slot as u8,
                param: k as u8,
            });
        }
    }
    for (slot, send) in t.sends.iter().enumerate() {
        if send.bus.is_some() {
            choices.push(AutoTarget::Send { slot: slot as u8 });
        }
    }
    choices.extend(prowave_document::instrument_automation::targets(t));
    choices
}

/// How the Parameter list writes `target`: its name, with a dot when it has points.
pub fn target_text(t: &Track, target: AutoTarget) -> String {
    let dot = if t.auto.lane(target).is_empty() {
        "  "
    } else {
        "• "
    };
    format!("{dot}{}", lane_label(t, target))
}

/// Takes every point of the lane away.
pub fn clear_lane(t: &mut Track, target: AutoTarget) {
    t.auto.lane_mut(target).clear();
    t.auto.prune();
}

/// The values a horizontal line marks: 0 dB, or the centre.
pub fn marks(target: AutoTarget) -> &'static [f32] {
    match target {
        AutoTarget::Volume => &[6.0, 0.0, -6.0, -20.0, -40.0],
        AutoTarget::Pan => &[-1.0, 0.0, 1.0],
        AutoTarget::Fx { .. } | AutoTarget::Send { .. } | AutoTarget::Instrument { .. } => {
            &[0.0, 0.25, 0.5, 0.75, 1.0]
        }
        AutoTarget::Position { axis: 2 } => &[0.0, 0.5, 1.0],
        AutoTarget::Position { .. } => &[-1.0, 0.0, 1.0],
    }
}

/// The editor's drawing area and the beats and parameter it shows.
#[derive(Clone, Copy, Debug)]
pub struct Plot {
    pub left: f32,
    pub top: f32,
    pub width: f32,
    pub height: f32,
    pub from: f64,
    pub span: f64,
    pub target: AutoTarget,
}

impl Plot {
    /// Where a point of the lane is.
    pub fn pos(&self, beat: f64, value: f32) -> (f32, f32) {
        (
            self.left + ((beat - self.from) / self.span) as f32 * self.width,
            self.top + self.height - frac_of(self.target, value) * self.height,
        )
    }

    /// The beat and value under a position.
    pub fn read(&self, (x, y): (f32, f32)) -> (f64, f32) {
        let across = ((x - self.left) / self.width).clamp(0.0, 1.0);
        let beat = self.from + f64::from(across) * self.span;
        let f = (self.top + self.height - y) / self.height;
        (beat, value_of(self.target, f))
    }

    /// Where the handle that bends the stretch after point `i` is.
    pub fn handle(&self, points: &[AutoPoint], i: usize) -> Option<(f32, f32)> {
        let (a, b) = (points.get(i)?, points.get(i + 1)?);
        let v = a.value + (b.value - a.value) * curve_shape(0.5, a.curve);
        Some(self.pos((a.beat + b.beat) / 2.0, v))
    }

    /// The curve of `points` across the whole area.
    pub fn line(&self, points: &[AutoPoint]) -> Vec<(f32, f32)> {
        let (Some(first), Some(last)) = (points.first(), points.last()) else {
            return Vec::new();
        };
        let mut line = Vec::with_capacity(points.len() * 8 + 2);
        line.push((self.left, self.pos(first.beat, first.value).1));
        for (i, a) in points.iter().enumerate() {
            line.push(self.pos(a.beat, a.value));
            if let Some(b) = points.get(i + 1) {
                if a.curve != 0.0 || a.handles.is_some() {
                    for k in 1..CURVE_STEPS {
                        let t = k as f32 / CURVE_STEPS as f32;
                        let v = a.value + (b.value - a.value) * a.shape(t);
                        line.push(self.pos(a.beat + (b.beat - a.beat) * f64::from(t), v));
                    }
                }
            }
        }
        line.push((self.left + self.width, self.pos(last.beat, last.value).1));
        line
    }

    fn near_point(&self, points: &[AutoPoint], (x, y): (f32, f32)) -> Option<usize> {
        points.iter().position(|pt| {
            let (px, py) = self.pos(pt.beat, pt.value);
            (px - x).hypot(py - y) <= GRAB
        })
    }

    /// The bend handle within reach: a stretch with two handles, or a level one, has none.
    fn near_handle(&self, points: &[AutoPoint], (x, y): (f32, f32)) -> Option<usize> {
        (0..points.len().saturating_sub(1)).find(|&i| {
            points[i].handles.is_none()
                && points[i].value != points[i + 1].value
                && self
                    .handle(points, i)
                    .is_some_and(|(px, py)| (px - x).hypot(py - y) <= GRAB)
        })
    }

    fn near_bezier(&self, points: &[AutoPoint], at: (f32, f32)) -> Option<(usize, u8)> {
        let to_pos = |beat, value| self.pos(beat, value);
        (0..points.len().saturating_sub(1)).find_map(|i| {
            let (a, b) = (&points[i], &points[i + 1]);
            bezier::near(a, b, &to_pos, at, GRAB).map(|which| (i, which))
        })
    }

    /// The point whose value the pointer at `at` shows, else the value there.
    pub fn under(&self, points: &[AutoPoint], at: (f32, f32)) -> (f64, f32) {
        match self.near_point(points, at) {
            Some(i) => (points[i].beat, points[i].value),
            None => self.read(at),
        }
    }

    /// What the pointer's place says: the value and the bar.
    pub fn hint(&self, p: &Project, track: usize, at: (f32, f32)) -> Option<String> {
        let t = p.tracks.get(track)?;
        let (beat, value) = self.under(t.auto.lane(self.target), at);
        let bar = p.beats_to_bar(beat) + 1.0;
        Some(format!(
            "{} · {:.2}",
            value_text(t, self.target, value),
            bar
        ))
    }

    /// A drag begins at `at`: what it holds. Shift on a bend handle gives its stretch two
    /// handles; from empty space a new point is made and moved.
    pub fn press(
        &self,
        p: &mut Project,
        track: usize,
        at: (f32, f32),
        shift: bool,
    ) -> Option<Drag> {
        let t = p.tracks.get_mut(track)?;
        let points = t.auto.lane(self.target);
        if let Some(i) = self.near_point(points, at) {
            return Some(Drag::Point(i));
        }
        if let Some((i, which)) = self.near_bezier(points, at) {
            return Some(Drag::Bezier(i, which));
        }
        if let Some(i) = self.near_handle(points, at) {
            if !shift {
                return Some(Drag::Curve(i));
            }
            // It starts from the bend the stretch has.
            let lane = t.auto.lane_mut(self.target);
            lane[i].handles = Some(bezier::from_bend(&lane[i]));
            lane[i].curve = 0.0;
            return Some(Drag::Bezier(i, 0));
        }
        let (beat, value) = self.read(at);
        t.auto.set_point(self.target, beat, value);
        t.auto
            .lane(self.target)
            .iter()
            .position(|pt| (pt.beat - beat).abs() < 1e-9)
            .map(Drag::Point)
    }

    /// The drag holding `drag` is at `at`.
    pub fn drag(&self, p: &mut Project, track: usize, drag: Drag, at: (f32, f32)) {
        let (beat, value) = self.read(at);
        let Some(t) = p.tracks.get_mut(track) else {
            return;
        };
        if t.auto.lane(self.target).is_empty() {
            return;
        }
        let lane = t.auto.lane_mut(self.target);
        match drag {
            Drag::Point(i) if i < lane.len() => {
                // A point stays between its neighbours.
                let lo = if i == 0 { 0.0 } else { lane[i - 1].beat + 1e-4 };
                let hi = lane.get(i + 1).map_or(f64::MAX, |n| n.beat - 1e-4);
                lane[i].beat = beat.clamp(lo, hi.max(lo));
                lane[i].value = value;
            }
            Drag::Bezier(i, which) if i + 1 < lane.len() => {
                let next = lane[i + 1];
                bezier::move_to(&mut lane[i], &next, which, beat, value);
            }
            Drag::Curve(i) if i + 1 < lane.len() => {
                let (a, c) = (lane[i], lane[i + 1]);
                if c.value != a.value {
                    lane[i].curve = curve_from_fraction((value - a.value) / (c.value - a.value));
                }
            }
            _ => {}
        }
    }

    /// A click on empty space adds a point.
    pub fn click(&self, p: &mut Project, track: usize, at: (f32, f32)) {
        let Some(t) = p.tracks.get_mut(track) else {
            return;
        };
        let points = t.auto.lane(self.target);
        if self.near_point(points, at).is_none()
            && self.near_handle(points, at).is_none()
            && self.near_bezier(points, at).is_none()
        {
            let (beat, value) = self.read(at);
            t.auto.set_point(self.target, beat, value);
        }
    }

    /// A double or right click: the point goes, a stretch's two handles go, or its bend.
    pub fn remove(&self, p: &mut Project, track: usize, at: (f32, f32)) {
        let Some(t) = p.tracks.get_mut(track) else {
            return;
        };
        let points = t.auto.lane(self.target);
        let point = self.near_point(points, at);
        let handles = self.near_bezier(points, at);
        let bend = self.near_handle(points, at);
        if point.is_none() && handles.is_none() && bend.is_none() {
            return;
        }
        let lane = t.auto.lane_mut(self.target);
        if let Some(i) = point {
            if i < lane.len() {
                lane.remove(i);
            }
        } else if let Some((i, _)) = handles {
            if i < lane.len() {
                lane[i].handles = None;
            }
        } else if let Some(i) = bend {
            if i < lane.len() {
                lane[i].curve = 0.0;
            }
        }
        t.auto.prune();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bend_handle_puts_the_middle_of_a_stretch_where_it_is_dragged() {
        for f in [0.05f32, 0.2, 0.4, 0.5, 0.6, 0.8, 0.95] {
            let c = curve_from_fraction(f);
            assert!((-1.0..=1.0).contains(&c));
            let back = curve_shape(0.5, c);
            // Within what the bend can reach (the ends of its range hold the nearest).
            let expected = f.clamp(curve_shape(0.5, 1.0), curve_shape(0.5, -1.0));
            assert!((back - expected).abs() < 0.01, "{f}: {back} vs {expected}");
        }
        assert_eq!(curve_from_fraction(0.5), 0.0);
    }
}
