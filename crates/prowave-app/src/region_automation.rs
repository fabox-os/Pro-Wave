//! Region automation (Logic Pro: Region automation): the fader, pan, send and effect lanes kept
//! inside a region, with beats counted from the region's start, so they move, copy and loop with
//! it. Over its region a region lane takes the place of the track's lane; elsewhere the track
//! plays its own automation, or the fader and knobs when it has none.
//!
//! The engine knows only track lanes: [`lanes_of`] folds the region lanes into them.
use crate::model::{AutoMode, AutoPoint, AutoTarget, Project, Region, Track};
use prowave_engine::{lane_value, MAX_AUTO_POINTS, MAX_FX_PARAMS, MAX_INSERTS, MAX_SENDS};
use std::borrow::Cow;

/// Samples taken along a bent stretch that a region boundary cuts.
const CURVE_SAMPLES: usize = 16;

/// The most lanes one region keeps.
pub(crate) const MAX_REGION_LANES: usize = 64;

/// One lane of a region; its beats are quarter notes from the region's start.
#[derive(Clone, Debug, PartialEq)]
pub struct RegionLane {
    pub target: AutoTarget,
    pub points: Vec<AutoPoint>,
}

/// The automation kept in a region.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RegionAuto {
    pub lanes: Vec<RegionLane>,
}

impl RegionAuto {
    pub fn is_empty(&self) -> bool {
        self.lanes.iter().all(|l| l.points.is_empty())
    }

    /// The points of the lane of `target` (empty when the region does not automate it).
    pub fn lane(&self, target: AutoTarget) -> &[AutoPoint] {
        self.lanes
            .iter()
            .find(|l| l.target == target)
            .map_or(&[], |l| &l.points)
    }

    /// The lane of `target`, made if there was none.
    pub fn lane_mut(&mut self, target: AutoTarget) -> &mut Vec<AutoPoint> {
        let i = match self.lanes.iter().position(|l| l.target == target) {
            Some(i) => i,
            None => {
                self.lanes.push(RegionLane {
                    target,
                    points: Vec::new(),
                });
                self.lanes.len() - 1
            }
        };
        &mut self.lanes[i].points
    }

    /// Drops the lanes that have no point left.
    pub fn prune(&mut self) {
        self.lanes.retain(|l| !l.points.is_empty());
    }

    pub(crate) fn to_doc(&self) -> Vec<prowave_project::RegionLaneDoc> {
        self.lanes
            .iter()
            .filter(|l| !l.points.is_empty())
            .map(|l| {
                let (lane, slot, param) = match l.target {
                    AutoTarget::Volume => ("volume", 0, 0),
                    AutoTarget::Pan => ("pan", 0, 0),
                    AutoTarget::Fx { slot, param } => ("fx", slot, param),
                    AutoTarget::Send { slot } => ("send", slot, 0),
                    AutoTarget::Instrument { param } => ("instrument", 0, param),
                    AutoTarget::Position { axis } => ("position", 0, axis),
                };
                prowave_project::RegionLaneDoc {
                    lane: lane.into(),
                    slot,
                    param,
                    points: crate::project_io::points_to_doc(&l.points),
                }
            })
            .collect()
    }

    /// The lanes of a project file: unknown ones, ones out of range and repeats are dropped.
    pub(crate) fn from_doc(docs: &[prowave_project::RegionLaneDoc]) -> Self {
        let mut auto = Self::default();
        for d in docs.iter().take(4 * MAX_REGION_LANES) {
            let target = match d.lane.as_str() {
                "volume" => AutoTarget::Volume,
                "pan" => AutoTarget::Pan,
                "fx" if usize::from(d.slot) < MAX_INSERTS
                    && usize::from(d.param) < MAX_FX_PARAMS =>
                {
                    AutoTarget::Fx {
                        slot: d.slot,
                        param: d.param,
                    }
                }
                "send" if usize::from(d.slot) < MAX_SENDS => AutoTarget::Send { slot: d.slot },
                "instrument" => AutoTarget::Instrument { param: d.param },
                "position" if d.param < 3 => AutoTarget::Position { axis: d.param },
                _ => continue,
            };
            if auto.lanes.len() >= MAX_REGION_LANES || !auto.lane(target).is_empty() {
                continue;
            }
            let points = crate::project_io::points_from_doc(target, &d.points);
            if !points.is_empty() {
                *auto.lane_mut(target) = points;
            }
        }
        auto
    }

    /// The parts before and after `at` beats from the region's start (the right one counted
    /// from `at`), as a split of the region leaves them.
    pub fn split(&self, at: f64) -> (RegionAuto, RegionAuto) {
        let mut left = RegionAuto::default();
        let mut right = RegionAuto::default();
        for l in &self.lanes {
            let Some(base) = l.points.first().map(|p| p.value) else {
                continue;
            };
            *left.lane_mut(l.target) = slice(&l.points, base, 0.0, at);
            *right.lane_mut(l.target) = shifted(&slice(&l.points, base, at, f64::INFINITY), -at);
        }
        (left, right)
    }

    /// Puts the lanes of a region that starts `offset` beats after this one's start behind them.
    pub fn join(&mut self, next: &RegionAuto, offset: f64) {
        for l in &next.lanes {
            let Some(base) = l.points.first().map(|p| p.value) else {
                continue;
            };
            let have = self.lane(l.target);
            let mut points = if have.is_empty() {
                Vec::new()
            } else {
                slice(have, base, 0.0, offset)
            };
            points.extend(shifted(&l.points, offset));
            points.truncate(MAX_AUTO_POINTS);
            *self.lane_mut(l.target) = points;
        }
    }
}

fn shifted(points: &[AutoPoint], by: f64) -> Vec<AutoPoint> {
    points
        .iter()
        .map(|p| AutoPoint {
            beat: (p.beat + by).max(0.0),
            ..*p
        })
        .collect()
}

/// The stretch `from..to` of a lane, with a point at each end. `base` is the value of a lane
/// without points. `to` may be infinite: the last value then holds.
pub(crate) fn slice(points: &[AutoPoint], base: f32, from: f64, to: f64) -> Vec<AutoPoint> {
    let value = |beat: f64| lane_value(points, beat).unwrap_or(base);
    if to <= from {
        return Vec::new();
    }
    let mut knots = vec![from];
    knots.extend(
        points
            .iter()
            .map(|p| p.beat)
            .filter(|&b| b > from && b < to),
    );
    if to.is_finite() {
        knots.push(to);
    }
    let mut out = Vec::with_capacity(knots.len());
    for (k, &a) in knots.iter().enumerate() {
        let next = knots.get(k + 1).copied();
        // The stretch of the lane that covers `a`, when `a` is between two of its points.
        let i = points.partition_point(|p| p.beat <= a);
        let covering = (i > 0 && i < points.len()).then(|| (points[i - 1], points[i]));
        let exact = |x: AutoPoint, y: AutoPoint| x.beat == a && next == Some(y.beat);
        match (covering, next) {
            (Some((x, y)), Some(_)) if exact(x, y) => out.push(AutoPoint {
                beat: a,
                value: value(a),
                curve: x.curve,
                handles: x.handles,
            }),
            (Some((x, _)), Some(b)) if x.curve != 0.0 || x.handles.is_some() => {
                for s in 0..CURVE_SAMPLES {
                    let beat = a + (b - a) * s as f64 / CURVE_SAMPLES as f64;
                    out.push(AutoPoint::new(beat, value(beat)));
                }
            }
            _ => out.push(AutoPoint::new(a, value(a))),
        }
    }
    // Where two points share a beat (a step), both ends keep their own side of it.
    if let Some(first) = out.first_mut() {
        first.value = value(from);
    }
    if to.is_finite() {
        if let Some(last) = out.last_mut() {
            let before = points.iter().find(|p| p.beat == to).map(|p| p.value);
            last.value = before.unwrap_or_else(|| value(to));
        }
    }
    out
}

/// A region's part in a track lane: it starts at `start`, lasts `len` and plays `points`.
struct Span<'a> {
    start: f64,
    len: f64,
    points: &'a [AutoPoint],
}

/// The places where the regions of `t` play their own lane of `target`, in order; a region
/// that starts later takes over from an earlier one.
fn spans<'a>(
    p: &'a Project,
    t: &'a Track,
    target: AutoTarget,
    only: impl Fn(usize) -> bool,
) -> Vec<Span<'a>> {
    let mut out = Vec::new();
    for (i, r) in t.regions.iter().enumerate() {
        let points = r.auto.lane(target);
        if points.is_empty() || r.params.mute || !only(i) {
            continue;
        }
        out.push(Span {
            start: p.region_start_beats(r),
            len: p.region_len_beats(r),
            points,
        });
        out.extend(
            p.loop_repeats(r)
                .into_iter()
                .map(|(start, len)| Span { start, len, points }),
        );
    }
    out.sort_by(|a, b| a.start.total_cmp(&b.start));
    for i in 1..out.len() {
        let next = out[i].start;
        let prev = &mut out[i - 1];
        prev.len = prev.len.min(next - prev.start);
    }
    out
}

/// The track lane `points` (with `base` where it has none) with the regions that `only` picks
/// taking its place over their spans.
pub(crate) fn merged(
    p: &Project,
    t: &Track,
    target: AutoTarget,
    points: &[AutoPoint],
    base: f32,
    only: impl Fn(usize) -> bool,
) -> Vec<AutoPoint> {
    let spans = spans(p, t, target, only);
    if spans.is_empty() {
        return points.to_vec();
    }
    let mut out = Vec::new();
    let mut at = 0.0;
    for s in &spans {
        out.extend(slice(points, base, at, s.start));
        let own = slice(s.points, base, 0.0, s.len);
        out.extend(shifted(&own, s.start));
        at = s.start + s.len;
        if out.len() >= MAX_AUTO_POINTS {
            break;
        }
    }
    out.extend(slice(points, base, at, f64::INFINITY));
    out.truncate(MAX_AUTO_POINTS);
    out
}

/// The value the control of `t` has on its own (the fader, the knob, the parameter).
pub(crate) fn static_value(t: &Track, target: AutoTarget) -> f32 {
    crate::automation::current(t, target)
}

/// Every target the regions of `t` automate, each once.
pub(crate) fn region_targets(t: &Track) -> Vec<AutoTarget> {
    let mut out: Vec<AutoTarget> = Vec::new();
    for l in t.regions.iter().flat_map(|r| &r.auto.lanes) {
        if !l.points.is_empty() && !out.contains(&l.target) {
            out.push(l.target);
        }
    }
    out
}

/// One lane of the engine: its target, the points to play, and whether the strip plays them.
pub(crate) type Played<'a> = (AutoTarget, Cow<'a, [AutoPoint]>, bool);

/// The lanes the engine should play for track `t`: its own, with the region lanes folded in.
/// Region lanes play even when the track's automation mode is Off, as in Logic.
pub(crate) fn lanes_of<'a>(p: &'a Project, t: &'a Track) -> impl Iterator<Item = Played<'a>> {
    let in_regions = region_targets(t);
    let only_in_regions: Vec<AutoTarget> = in_regions
        .iter()
        .copied()
        .filter(|&target| t.auto.lane(target).is_empty())
        .collect();
    let own = t.auto.lanes().filter(|(_, points)| !points.is_empty());
    own.chain(only_in_regions.into_iter().map(|target| (target, &[][..])))
        .map(move |(target, points)| {
            // A Trim pass plays the lane as it was when it started, plus its offset.
            let trimmed = crate::trim::offset(t, target).map(|(_, original)| original);
            let points = trimmed.unwrap_or(points);
            let follows = trimmed.is_some() || t.auto.follows(target);
            if !in_regions.contains(&target) {
                return (target, Cow::Borrowed(points), follows);
            }
            let off = t.auto.mode == AutoMode::Off;
            let points = if off { &[][..] } else { points };
            let base = static_value(t, target);
            (
                target,
                Cow::Owned(merged(p, t, target, points, base, |_| true)),
                off || follows,
            )
        })
}

/// The region of `t` under `beat` (the one that starts last where several overlap).
pub(crate) fn region_at(p: &Project, t: &Track, beat: f64) -> Option<usize> {
    let covers = |r: &Region| beat >= p.region_start_beats(r) && beat < p.region_end_beats(r);
    t.regions
        .iter()
        .enumerate()
        .filter(|(_, r)| covers(r))
        .max_by(|a, b| a.1.start_bar.total_cmp(&b.1.start_bar))
        .map(|(i, _)| i)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn pts(list: &[(f64, f32)]) -> Vec<AutoPoint> {
        list.iter().map(|&(b, v)| AutoPoint::new(b, v)).collect()
    }

    fn values(points: &[AutoPoint], at: &[f64]) -> Vec<f32> {
        at.iter().map(|&b| lane_value(points, b).unwrap()).collect()
    }

    #[test]
    fn a_slice_keeps_the_shape_it_cuts() {
        let lane = pts(&[(0.0, 0.0), (4.0, 1.0)]);
        let s = slice(&lane, 0.0, 1.0, 3.0);
        assert_eq!(values(&s, &[1.0, 2.0, 3.0]), [0.25, 0.5, 0.75]);
    }

    #[test]
    fn a_bent_stretch_cut_in_the_middle_still_bends() {
        let mut lane = pts(&[(0.0, 0.0), (4.0, 1.0)]);
        lane[0].curve = 0.8;
        let s = slice(&lane, 0.0, 1.0, 3.0);
        for beat in [1.0, 1.5, 2.0, 2.5, 3.0] {
            let want = lane_value(&lane, beat).unwrap();
            assert!(
                (lane_value(&s, beat).unwrap() - want).abs() < 0.02,
                "{beat}"
            );
        }
    }

    #[test]
    fn a_region_lane_takes_over_inside_the_region_only() {
        let mut p = Project::demo();
        let t = &mut p.tracks[0];
        t.regions[0].start_bar = 2.0;
        t.regions[0].len_bars = 1.0;
        *t.regions[0].auto.lane_mut(AutoTarget::Pan) = pts(&[(0.0, 0.5), (4.0, 0.5)]);
        t.auto.pan = pts(&[(0.0, -0.5)]);
        let t = &p.tracks[0];
        let m = merged(&p, t, AutoTarget::Pan, &t.auto.pan, 0.0, |_| true);
        assert_eq!(values(&m, &[1.0, 5.0, 9.0]), [-0.5, 0.5, -0.5]);
        // With no track lane the knob's own value is played around the region.
        let m = merged(&p, t, AutoTarget::Pan, &[], 0.1, |_| true);
        assert_eq!(values(&m, &[1.0, 5.0, 9.0]), [0.1, 0.5, 0.1]);
    }

    #[test]
    fn a_looped_region_repeats_its_lane() {
        let mut p = Project::demo();
        let r = &mut p.tracks[0].regions[0];
        r.start_bar = 1.0;
        r.len_bars = 1.0;
        r.params.loop_beats = 4.0;
        *r.auto.lane_mut(AutoTarget::Pan) = pts(&[(0.0, -1.0), (4.0, 1.0)]);
        let t = &p.tracks[0];
        let m = merged(&p, t, AutoTarget::Pan, &[], 0.0, |_| true);
        assert_eq!(values(&m, &[1.0, 5.0]), [-0.5, -0.5]);
    }

    #[test]
    fn a_split_lane_plays_as_before() {
        let mut auto = RegionAuto::default();
        *auto.lane_mut(AutoTarget::Volume) = pts(&[(0.0, -12.0), (8.0, -4.0)]);
        let (left, mut right) = auto.split(4.0);
        assert_eq!(
            values(left.lane(AutoTarget::Volume), &[0.0, 2.0]),
            [-12.0, -10.0]
        );
        assert_eq!(
            values(right.lane(AutoTarget::Volume), &[0.0, 2.0]),
            [-8.0, -6.0]
        );
        let mut joined = left;
        joined.join(&right, 4.0);
        assert_eq!(
            values(joined.lane(AutoTarget::Volume), &[2.0, 6.0]),
            [-10.0, -6.0]
        );
        right.prune();
        assert!(!right.is_empty());
    }
}
