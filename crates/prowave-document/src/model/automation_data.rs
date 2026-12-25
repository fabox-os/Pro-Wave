//! The automation of one channel strip: its lanes and their points, and how a pass writes
//! them.

use super::*;

/// What an automation lane moves and its points (the engine's own types).
pub use crate::instrument_automation::InstrumentLane;
pub use prowave_engine::{AutoPoint, AutoTarget};

/// The automation of one effect parameter: slot and parameter number, and the points, whose
/// values are positions 0..=1 along the parameter's range.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct FxLane {
    pub slot: u8,
    pub param: u8,
    pub points: Vec<AutoPoint>,
}

/// The automation of one send level: the send slot (0..MAX_SENDS), and the points, whose values
/// are knob positions 0..=1.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct SendLane {
    pub slot: u8,
    pub points: Vec<AutoPoint>,
}

/// Automation of one channel strip: a lane for the fader (dB), one for the pan knob, one for
/// each effect parameter and one for each send level, as points in order of beat, and what the
/// strip is doing with them.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Automation {
    pub mode: AutoMode,
    pub volume: Vec<AutoPoint>,
    pub pan: Vec<AutoPoint>,
    pub fx: Vec<FxLane>,
    pub sends: Vec<SendLane>,
    /// The hosted instrument's parameters.
    pub instrument: Vec<InstrumentLane>,
    /// The track's place in the Dolby Atmos room: x, y and elevation.
    pub spatial: [Vec<AutoPoint>; 3],
    /// The control held (Touch), or held and let go but still writing (Latch): the strip
    /// plays that control's own value, not its lane. Not saved.
    pub held: Option<AutoTarget>,
    /// The lane the Automation editor shows, and Write mode writes. Not saved.
    pub shown: AutoTarget,
    /// The beat and value last written in this pass, so the next write replaces what lies
    /// between. Not saved.
    pub last: Option<(f64, f32)>,
    /// `last` of the three lanes of the place in the room. Not saved.
    pub spatial_last: Option<(f64, [f32; 3])>,
    /// Trim: in Touch and Latch a held control moves its lane instead of replacing it.
    pub trim: bool,
    /// The Trim pass in progress. Not saved.
    pub trim_pass: Option<crate::trim::TrimPass>,
}

/// Points closer than this (in beats) are written as one unless the value moves.
const WRITE_STEP: f64 = 0.125;

impl Automation {
    /// The points of the lane of `target` (none if it has no lane).
    pub fn lane(&self, target: AutoTarget) -> &[AutoPoint] {
        match target {
            AutoTarget::Volume => &self.volume,
            AutoTarget::Pan => &self.pan,
            AutoTarget::Fx { slot, param } => self
                .fx
                .iter()
                .find(|l| l.slot == slot && l.param == param)
                .map_or(&[], |l| &l.points),
            AutoTarget::Send { slot } => self
                .sends
                .iter()
                .find(|l| l.slot == slot)
                .map_or(&[], |l| &l.points),
            AutoTarget::Instrument { param } => self
                .instrument
                .iter()
                .find(|l| l.param == param)
                .map_or(&[], |l| &l.points),
            AutoTarget::Position { axis } => &self.spatial[usize::from(axis).min(2)],
        }
    }

    /// The points of the lane of `target`, made if it had none (see [`Automation::prune`]).
    pub fn lane_mut(&mut self, target: AutoTarget) -> &mut Vec<AutoPoint> {
        match target {
            AutoTarget::Volume => &mut self.volume,
            AutoTarget::Pan => &mut self.pan,
            AutoTarget::Fx { slot, param } => {
                let i = match self
                    .fx
                    .iter()
                    .position(|l| l.slot == slot && l.param == param)
                {
                    Some(i) => i,
                    None => {
                        self.fx.push(FxLane {
                            slot,
                            param,
                            points: Vec::new(),
                        });
                        self.fx.len() - 1
                    }
                };
                &mut self.fx[i].points
            }
            AutoTarget::Send { slot } => {
                let i = match self.sends.iter().position(|l| l.slot == slot) {
                    Some(i) => i,
                    None => {
                        self.sends.push(SendLane {
                            slot,
                            points: Vec::new(),
                        });
                        self.sends.len() - 1
                    }
                };
                &mut self.sends[i].points
            }
            AutoTarget::Instrument { param } => {
                crate::instrument_automation::lane_mut(&mut self.instrument, param)
            }
            AutoTarget::Position { axis } => &mut self.spatial[usize::from(axis).min(2)],
        }
    }

    /// Every lane (the fader's and the pan's first), with its points; for walking over them
    /// without making a list.
    pub fn lanes(&self) -> impl Iterator<Item = (AutoTarget, &[AutoPoint])> {
        [
            (AutoTarget::Volume, &self.volume[..]),
            (AutoTarget::Pan, &self.pan[..]),
        ]
        .into_iter()
        .chain(self.fx.iter().map(|l| {
            (
                AutoTarget::Fx {
                    slot: l.slot,
                    param: l.param,
                },
                &l.points[..],
            )
        }))
        .chain(
            self.sends
                .iter()
                .map(|l| (AutoTarget::Send { slot: l.slot }, &l.points[..])),
        )
        .chain(
            self.instrument
                .iter()
                .map(|l| (AutoTarget::Instrument { param: l.param }, &l.points[..])),
        )
        .chain(
            (0u8..3)
                .zip(&self.spatial)
                .map(|(axis, l)| (AutoTarget::Position { axis }, &l[..])),
        )
    }

    /// Whether any lane has points.
    pub fn has_lane(&self) -> bool {
        self.lanes().any(|(_, pts)| !pts.is_empty())
    }

    /// Takes away the effect and send lanes that have no points.
    pub fn prune(&mut self) {
        self.fx.retain(|l| !l.points.is_empty());
        self.sends.retain(|l| !l.points.is_empty());
        self.instrument.retain(|l| !l.points.is_empty());
    }

    /// Whether the engine plays the lane of `target` (rather than the fader or knob).
    pub fn follows(&self, target: AutoTarget) -> bool {
        match self.mode {
            AutoMode::Off | AutoMode::Write => false,
            AutoMode::Read => true,
            // The three axes are one puck: holding one holds them all.
            AutoMode::Touch | AutoMode::Latch => {
                !matches!(
                    (self.held, target),
                    (
                        Some(AutoTarget::Position { .. }),
                        AutoTarget::Position { .. }
                    )
                ) && self.held != Some(target)
            }
        }
    }

    /// The lane's value at `beat`, if the strip plays the lane and it has points.
    pub fn played(&self, target: AutoTarget, beat: f64) -> Option<f32> {
        if !self.follows(target) {
            return None;
        }
        prowave_engine::lane_value(self.lane(target), beat)
    }

    /// The most points one lane keeps.
    pub const MAX_POINTS: usize = prowave_engine::MAX_AUTO_POINTS;

    /// Sets the point at `beat` (adds it, or moves the value of the one already there),
    /// keeping the lane in order.
    pub fn set_point(&mut self, target: AutoTarget, beat: f64, value: f32) {
        if !beat.is_finite() || !value.is_finite() || beat < 0.0 {
            return;
        }
        let (lo, hi) = Self::range(target);
        let value = value.clamp(lo, hi);
        let pts = self.lane_mut(target);
        let i = pts.partition_point(|p| p.beat < beat);
        if i < pts.len() && (pts[i].beat - beat).abs() < 1e-9 {
            pts[i].value = value;
        } else if pts.len() < Self::MAX_POINTS {
            pts.insert(i, AutoPoint::new(beat, value));
        }
        self.prune();
    }

    /// The range of a lane's values (an effect's lane holds positions 0..=1).
    pub fn range(target: AutoTarget) -> (f32, f32) {
        match target {
            AutoTarget::Volume => (-60.0, 6.0),
            AutoTarget::Pan => (-1.0, 1.0),
            AutoTarget::Fx { .. } | AutoTarget::Send { .. } | AutoTarget::Instrument { .. } => {
                (0.0, 1.0)
            }
            AutoTarget::Position { axis } => prowave_engine::spatial::axis_range(usize::from(axis)),
        }
    }

    /// Writes the control's value while playing: the points between the last write of this
    /// pass and `beat` are replaced by the new one. Writes close together are skipped unless
    /// the value moved, or `force` (the end of a pass).
    pub fn write(&mut self, target: AutoTarget, beat: f64, value: f32, force: bool) {
        if !beat.is_finite() || !value.is_finite() {
            return;
        }
        let moved = match target {
            AutoTarget::Volume => 0.1,
            AutoTarget::Pan => 0.01,
            AutoTarget::Fx { .. } | AutoTarget::Send { .. } | AutoTarget::Instrument { .. } => {
                0.004
            }
            AutoTarget::Position { .. } => 0.01,
        };
        let last = self.last.filter(|(b, _)| beat >= *b);
        if let Some((lb, lv)) = last {
            if !force && beat - lb < WRITE_STEP && (value - lv).abs() < moved {
                return;
            }
            self.lane_mut(target)
                .retain(|p| p.beat <= lb || p.beat > beat);
        }
        self.set_point(target, beat, value);
        self.last = Some((beat, value));
    }

    /// Ends the pass: the next write starts a new one.
    pub fn end_pass(&mut self) {
        self.last = None;
        self.spatial_last = None;
        self.trim_pass = None;
    }

    /// Removes every point of every lane.
    pub fn clear(&mut self) {
        self.volume.clear();
        self.pan.clear();
        self.fx.clear();
        self.sends.clear();
        self.instrument.clear();
        self.spatial.iter_mut().for_each(Vec::clear);
        self.last = None;
    }

    /// The effect in `slot` was taken away: its lanes go, those of later effects move up.
    pub fn insert_removed(&mut self, slot: usize) {
        self.fx.retain(|l| l.slot as usize != slot);
        for l in self.fx.iter_mut().filter(|l| l.slot as usize > slot) {
            l.slot -= 1;
        }
        self.drop_stale_state();
    }

    /// The effects in slots `a` and `b` changed places.
    pub fn insert_swapped(&mut self, a: usize, b: usize) {
        for l in self.fx.iter_mut() {
            if l.slot as usize == a {
                l.slot = b as u8;
            } else if l.slot as usize == b {
                l.slot = a as u8;
            }
        }
        self.drop_stale_state();
    }

    /// The effect in `slot` was replaced by another kind: its lanes mean nothing now.
    pub fn insert_replaced(&mut self, slot: usize) {
        self.fx.retain(|l| l.slot as usize != slot);
        self.drop_stale_state();
    }

    /// Forget what was written or held about a lane that moved or went.
    fn drop_stale_state(&mut self) {
        self.last = None;
        if matches!(self.held, Some(AutoTarget::Fx { .. })) {
            self.held = None;
        }
        if matches!(self.shown, AutoTarget::Fx { .. }) {
            self.shown = AutoTarget::Volume;
        }
    }
}
