//! Sends, buses and automation (Logic: the channel strip's Sends, Aux tracks listening to a
//! bus, and Volume/Pan automation).
//!
//! Plain data, made on the UI thread and handed to the audio thread by [`crate::Command`]s.

use crate::curve::{curve_shape, Handles};

/// Sends in one channel strip.
pub const MAX_SENDS: usize = 8;
/// Buses a send can feed (Logic's Bus 1..256); an Aux track listens to one of them.
pub const MAX_BUSES: usize = 256;

/// One send of a channel strip.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SendSpec {
    /// Bus number 1..=[`MAX_BUSES`]; 0 is an empty slot.
    pub bus: u16,
    /// 0..=1, the knob position (see [`send_gain`]).
    pub level: f32,
    /// Taken before the fader and pan (the eye in Logic) instead of after.
    pub pre: bool,
    pub tap: SendTap,
}

/// Where a send is panned, and how much of the strip's pan it follows.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SendTap {
    /// Logic's Post Fader: after the fader but before the strip's pan. Otherwise a send that
    /// is not pre-fader is after both (Post Pan).
    pub before_pan: bool,
    /// Logic's Independent Pan: the send's own position, -1 (left) to 1 (right), in place of
    /// the strip's pan.
    pub pan: Option<f32>,
}

impl SendTap {
    /// The same with the position in range; one that is no number is the centre.
    pub fn sanitized(mut self) -> Self {
        self.pan = self.pan.map(|p| {
            if p.is_finite() {
                p.clamp(-1.0, 1.0)
            } else {
                0.0
            }
        });
        self
    }
}

/// Linear gain of a send knob at `level` (0..=1): silent at 0, about -6 dB at one half,
/// unity at 0.71 and +6 dB at the top.
pub fn send_gain(level: f32) -> f32 {
    if level.is_finite() {
        let l = level.clamp(0.0, 1.0);
        2.0 * l * l
    } else {
        0.0
    }
}

/// Where a channel strip's signal goes besides the output.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Route {
    /// The bus an Aux strip takes as its input (1..=[`MAX_BUSES`]); 0 for every other strip.
    pub bus_in: u16,
    /// The bus an audio track hears while it monitors, instead of a device input (Logic's bus
    /// input); 0 for none. Such a strip runs after the strips with effects and sends, so the
    /// bus is full when it is read.
    pub input_bus: u16,
    /// The bus the strip plays into instead of Stereo Out (Logic: the Output slot); 0 is
    /// Stereo Out.
    pub output: u16,
    pub sends: [SendSpec; MAX_SENDS],
}

impl Route {
    /// The highest bus number this route names (0 for none): the engine clears only the buses
    /// up to the highest one in use, not all [`MAX_BUSES`] at every sample.
    pub fn top_bus(&self) -> usize {
        let sends = self.sends.iter().map(|s| s.bus).max().unwrap_or(0);
        usize::from(self.bus_in.max(self.input_bus).max(self.output).max(sends)).min(MAX_BUSES)
    }

    /// The same route with every bus number put into range.
    pub fn sanitized(mut self) -> Self {
        let ok = |b: u16| b as usize <= MAX_BUSES;
        if !ok(self.bus_in) {
            self.bus_in = 0;
        }
        if !ok(self.input_bus) {
            self.input_bus = 0;
        }
        // An Aux strip runs after the strips that feed the buses, so it cannot feed one.
        if !ok(self.output) || self.bus_in > 0 {
            self.output = 0;
        }
        for s in self.sends.iter_mut() {
            if !ok(s.bus) {
                s.bus = 0;
            }
            s.level = if s.level.is_finite() {
                s.level.clamp(0.0, 1.0)
            } else {
                0.0
            };
            s.tap = s.tap.sanitized();
        }
        self
    }

    /// Whether the strip sends anything.
    pub fn has_sends(&self) -> bool {
        self.sends.iter().any(|s| s.bus > 0)
    }
}

/// What an automation lane moves.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum AutoTarget {
    /// The fader, in dB.
    #[default]
    Volume,
    /// The pan knob, -1 (left) to 1 (right).
    Pan,
    /// Parameter `param` of the effect in slot `slot` of the strip, as a position 0..=1
    /// along the parameter's range (see `ParamInfo::from_norm`).
    Fx { slot: u8, param: u8 },
    /// The level knob of send slot `slot` (0..[`MAX_SENDS`]), as a position 0..=1 (see
    /// [`send_gain`]).
    Send { slot: u8 },
    /// Parameter `param` of the strip's hosted instrument plug-in, as a position 0..=1 along
    /// the parameter's range.
    Instrument { param: u8 },
    /// Where the strip is in the Atmos room: axis 0 (x), 1 (y) or 2 (elevation), in the
    /// room's units (see `prowave_spatial::axis_range`).
    Position { axis: u8 },
}

impl AutoTarget {
    /// Whether the lane moves the strip's fader or pan knob (the rest move an effect, a send
    /// or the instrument).
    pub fn moves_fader(self) -> bool {
        matches!(self, AutoTarget::Volume | AutoTarget::Pan)
    }
}

/// One point of an automation lane. `curve` bends the stretch from this point to the next:
/// 0 is a straight line, above 0 it stays near this point's value and then moves (slow
/// start), below 0 it moves first and then settles (fast start); -1..=1. `handles`, when set,
/// shape the stretch instead: two Bezier handles.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AutoPoint {
    pub beat: f64,
    pub value: f32,
    pub curve: f32,
    pub handles: Option<Handles>,
}

impl AutoPoint {
    /// A point joined to the next one by a straight line.
    pub fn new(beat: f64, value: f32) -> Self {
        Self {
            beat,
            value,
            curve: 0.0,
            handles: None,
        }
    }

    /// The share of the way to the next point's value at share `t` of the time to it.
    pub fn shape(&self, t: f32) -> f32 {
        match self.handles {
            Some(h) => h.shape(t),
            None => curve_shape(t, self.curve),
        }
    }
}

/// The automation of one parameter of one strip: points in beats, sorted, joined by straight
/// lines; before the first point and after the last it keeps their value.
#[derive(Clone, Debug, PartialEq)]
pub struct AutoLane {
    pub track: u16,
    pub target: AutoTarget,
    /// The strip plays the lane (Read, or Touch and Latch while the fader is let go); else its
    /// own fader or knob rules.
    pub follow: bool,
    /// Added to the lane's value: dB for Volume (the level of the strip's VCA, or a Trim
    /// pass), the knob's own units for the others (a Trim pass).
    pub offset: f32,
    pub points: Vec<AutoPoint>,
}

impl AutoLane {
    /// The value at `beat`, or `None` for a lane without points.
    pub fn value_at(&self, beat: f64) -> Option<f32> {
        lane_value(&self.points, beat)
    }

    /// The lane with its points made safe: finite, in order, values in range, at most
    /// `MAX_AUTO_POINTS` of them.
    pub fn sanitized(mut self) -> Self {
        let (lo, hi) = match self.target {
            AutoTarget::Volume => (-96.0, 6.0),
            AutoTarget::Pan => (-1.0, 1.0),
            AutoTarget::Fx { .. } | AutoTarget::Send { .. } | AutoTarget::Instrument { .. } => {
                (0.0, 1.0)
            }
            AutoTarget::Position { axis } => prowave_spatial::axis_range(usize::from(axis)),
        };
        self.points
            .retain(|p| p.beat.is_finite() && p.beat >= 0.0 && p.value.is_finite());
        for p in self.points.iter_mut() {
            p.value = p.value.clamp(lo, hi);
            p.curve = if p.curve.is_finite() {
                p.curve.clamp(-1.0, 1.0)
            } else {
                0.0
            };
            p.handles = p.handles.map(Handles::sanitized);
        }
        self.points.sort_by(|a, b| a.beat.total_cmp(&b.beat));
        self.points.truncate(MAX_AUTO_POINTS);
        if !self.offset.is_finite() {
            self.offset = 0.0;
        }
        self
    }
}

/// The value at `beat` of points in order of beat, joined by lines (bent by each point's
/// `curve`); before the first and after the last it holds their value. `None` without points.
pub fn lane_value(pts: &[AutoPoint], beat: f64) -> Option<f32> {
    let first = pts.first()?;
    let last = pts.last()?;
    if beat <= first.beat {
        return Some(first.value);
    }
    if beat >= last.beat {
        return Some(last.value);
    }
    let i = pts.partition_point(|p| p.beat <= beat);
    let (a, b) = (pts[i - 1], pts[i]);
    let span = b.beat - a.beat;
    if span <= 0.0 {
        return Some(b.value);
    }
    let t = a.shape(((beat - a.beat) / span) as f32);
    Some(a.value + (b.value - a.value) * t)
}

/// Most points one lane keeps.
pub const MAX_AUTO_POINTS: usize = 20_000;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bus_number_past_the_last_bus_is_no_bus() {
        let route = Route {
            bus_in: MAX_BUSES as u16 + 1,
            input_bus: MAX_BUSES as u16 + 1,
            ..Route::default()
        }
        .sanitized();
        assert_eq!((route.bus_in, route.input_bus), (0, 0));
        let fed = Route {
            input_bus: MAX_BUSES as u16,
            ..Route::default()
        };
        assert_eq!(
            fed.top_bus(),
            MAX_BUSES,
            "the last bus is cleared with the others"
        );
    }

    fn lane(points: &[(f64, f32)]) -> AutoLane {
        AutoLane {
            track: 0,
            target: AutoTarget::Volume,
            follow: true,
            offset: 0.0,
            points: points.iter().map(|p| AutoPoint::new(p.0, p.1)).collect(),
        }
    }

    #[test]
    fn a_bent_stretch_starts_slow_or_fast_and_still_joins_its_ends() {
        let mut l = lane(&[(0.0, 0.0), (10.0, 10.0)]);
        assert_eq!(l.value_at(5.0), Some(5.0));
        l.points[0].curve = 1.0;
        let slow = l.value_at(5.0).unwrap_or(0.0);
        assert!(slow < 1.0, "slow start: {slow}");
        l.points[0].curve = -1.0;
        let fast = l.value_at(5.0).unwrap_or(0.0);
        assert!(fast > 9.0, "fast start: {fast}");
        for c in [-1.0, -0.4, 0.0, 0.7, 1.0] {
            l.points[0].curve = c;
            assert_eq!(l.value_at(0.0), Some(0.0));
            assert_eq!(l.value_at(10.0), Some(10.0));
            let mut last = -1.0;
            for k in 0..=20 {
                let v = l.value_at(k as f64 * 0.5).unwrap_or(f32::NAN);
                assert!(v >= last, "never goes back: {c} {k}");
                last = v;
            }
        }
        assert_eq!(curve_shape(0.5, f32::NAN), 0.5);
        assert_eq!(curve_shape(2.0, 0.5), 1.0);
        // Damaged curves are put into range.
        l.points[0].curve = 40.0;
        l.points[1].curve = f32::NAN;
        let l = l.sanitized();
        assert_eq!((l.points[0].curve, l.points[1].curve), (1.0, 0.0));
        // A lane of an effect parameter holds positions 0..1.
        let mut f = lane(&[(0.0, 4.0), (1.0, -3.0)]);
        f.target = AutoTarget::Fx { slot: 1, param: 2 };
        let f = f.sanitized();
        assert_eq!((f.points[0].value, f.points[1].value), (1.0, 0.0));
    }

    #[test]
    fn a_lane_holds_before_and_after_and_joins_points_with_lines() {
        let l = lane(&[(4.0, -6.0), (8.0, 0.0), (12.0, -60.0)]);
        assert_eq!(l.value_at(0.0), Some(-6.0));
        assert_eq!(l.value_at(6.0), Some(-3.0));
        assert_eq!(l.value_at(8.0), Some(0.0));
        assert_eq!(l.value_at(10.0), Some(-30.0));
        assert_eq!(l.value_at(99.0), Some(-60.0));
        assert_eq!(lane(&[]).value_at(1.0), None);
        // Two points at the same beat make a jump, not a division by zero.
        let j = lane(&[(2.0, 0.0), (2.0, -20.0)]);
        assert!(j.value_at(2.0).is_some_and(f32::is_finite));
    }

    #[test]
    fn damaged_lanes_and_routes_are_made_safe() {
        let l = lane(&[
            (f64::NAN, 1.0),
            (3.0, f32::NAN),
            (2.0, 100.0),
            (1.0, -500.0),
            (-1.0, 0.0),
        ])
        .sanitized();
        assert_eq!(
            l.points,
            [AutoPoint::new(1.0, -96.0), AutoPoint::new(2.0, 6.0)]
        );
        let mut sends = [SendSpec::default(); MAX_SENDS];
        sends[0] = SendSpec {
            bus: MAX_BUSES as u16 + 1,
            level: f32::NAN,
            pre: true,
            tap: SendTap::default(),
        };
        sends[1] = SendSpec {
            bus: 3,
            level: 5.0,
            pre: false,
            tap: SendTap::default(),
        };
        let r = Route {
            bus_in: 2000,
            input_bus: 0,
            output: 0,
            sends,
        }
        .sanitized();
        assert_eq!((r.bus_in, r.sends[0].bus, r.sends[0].level), (0, 0, 0.0));
        assert_eq!((r.sends[1].bus, r.sends[1].level), (3, 1.0));
        assert!(r.has_sends() && !Route::default().has_sends());
    }

    #[test]
    fn eight_sends_all_survive_sanitizing() {
        let mut sends = [SendSpec::default(); MAX_SENDS];
        for (index, send) in sends.iter_mut().enumerate() {
            send.bus = (index + 1) as u16;
            send.level = 0.5;
        }
        let route = Route {
            bus_in: 0,
            input_bus: 0,
            output: 0,
            sends,
        }
        .sanitized();
        assert_eq!(
            route.sends.iter().filter(|send| send.bus > 0).count(),
            MAX_SENDS
        );
        assert_eq!(route.sends[MAX_SENDS - 1].bus as usize, MAX_SENDS);
        assert!(route.has_sends());
    }

    #[test]
    fn the_send_knob_is_silent_at_zero_and_unity_near_three_quarters() {
        assert_eq!(send_gain(0.0), 0.0);
        assert!((send_gain(std::f32::consts::FRAC_1_SQRT_2) - 1.0).abs() < 0.001);
        assert!((send_gain(1.0) - 2.0).abs() < 1e-6);
        assert_eq!(send_gain(f32::NAN), 0.0);
        assert_eq!(send_gain(-4.0), 0.0);
    }
}
