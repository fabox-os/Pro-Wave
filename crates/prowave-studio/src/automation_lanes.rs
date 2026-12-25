//! View > Show Track Automation / Show Region Automation / Hide All Automation: automation lanes
//! drawn over the tracks, as in Logic Pro. A click on a lane adds a point, a drag moves it, a
//! double-click or a right-click removes it. Track lanes belong to the track; region lanes to
//! the region under the pointer, with beats counted from its start.
use crate::automation::{frac_of, lane_label, value_of};
use crate::automation_select;
use crate::automation_select::LaneTool;
use crate::i18n::{tr, trf};
use crate::menu_features::Feature;
use crate::model::{AutoMode, AutoPoint, AutoTarget, Track, TrackKind};
use crate::tracks_area::take_rows_height;
use crate::ViewState;
use prowave_engine::{lane_value, MAX_AUTO_POINTS};

pub use crate::model::Project;

pub const FEATURE: Feature = Feature {
    labels: LABELS,
    checkable: CHECKABLE,
    enabled,
    checked,
    apply,
    ..Feature::NONE
};

const LABELS: &[&str] = &[
    "Show Track Automation",
    "Show Region Automation",
    "Hide All Automation",
];
const CHECKABLE: &[&str] = &["Show Track Automation", "Show Region Automation"];

/// Which automation the lanes over the tracks show and edit.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LaneKind {
    Track,
    Region,
}

/// The lanes over the tracks.
#[derive(Default)]
pub struct LaneView {
    pub shown: Option<LaneKind>,
    /// The tool in hand, as far as the lanes are concerned.
    pub tool: LaneTool,
    pub selection: automation_select::State,
    pub drag: Option<Held>,
}

/// The point being dragged.
#[derive(Clone, Copy)]
pub struct Held {
    pub track: usize,
    pub region: Option<usize>,
    pub index: usize,
}

/// How close to a point a click has to be, in points.
pub const GRAB: f32 = 7.0;
/// Room above the highest and below the lowest value of a lane.
const INSET: f32 = 3.0;
/// The least height of a lane that is shown.
const LEAST: f32 = 8.0;
/// Points apart the samples of a lane's curve are.
const SAMPLE: f32 = 3.0;

/// Where a track's lane lies in its row, `height` high: how far below the row's top it starts,
/// under the regions' names, and ends, above the take and alternative rows. `None` when the
/// row has no lane (it is too low, or a folder's).
pub fn band(p: &Project, track: usize, height: f32) -> Option<(f32, f32)> {
    let t = p.tracks.get(track)?;
    let head = 1.0 + 14.0f32.min(height * 0.4);
    let bottom = height - take_rows_height(t) - 1.0;
    (t.kind != TrackKind::Folder && bottom - head >= LEAST).then_some((head, bottom))
}

/// Maps between a lane's beats and values and the screen.
pub struct Scale<'a> {
    /// The top and height of the lane's band.
    pub top: f32,
    pub height: f32,
    pub target: AutoTarget,
    /// The beat of the song the lane's beat 0 is at.
    pub origin: f64,
    pub x_of: &'a dyn Fn(f64) -> f32,
    pub beat_of: &'a dyn Fn(f32) -> f64,
}

impl Scale<'_> {
    pub fn y(&self, value: f32) -> f32 {
        let inner = self.height - 2.0 * INSET;
        self.top + self.height - INSET - frac_of(self.target, value) * inner
    }

    pub fn pos(&self, beat: f64, value: f32) -> (f32, f32) {
        ((self.x_of)(self.origin + beat), self.y(value))
    }

    /// The lane beat and value under `at`.
    pub fn read(&self, (x, y): (f32, f32)) -> (f64, f32) {
        let inner = self.height - 2.0 * INSET;
        let beat = ((self.beat_of)(x) - self.origin).max(0.0);
        let f = (self.top + self.height - INSET - y) / inner.max(1.0);
        (beat, value_of(self.target, f))
    }

    /// The point within reach of `at`.
    pub fn near(&self, points: &[AutoPoint], (x, y): (f32, f32)) -> Option<usize> {
        points
            .iter()
            .map(|p| {
                let (px, py) = self.pos(p.beat, p.value);
                (px - x).hypot(py - y)
            })
            .enumerate()
            .filter(|&(_, d)| d <= GRAB)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _)| i)
    }

    /// The curve of `points`, with `idle` where there are none, from `left` to `right`, and
    /// through every point in between.
    pub fn line(
        &self,
        points: &[AutoPoint],
        idle: f32,
        (left, right): (f32, f32),
    ) -> Vec<(f32, f32)> {
        if right <= left {
            return Vec::new();
        }
        let value = |x: f32| lane_value(points, (self.beat_of)(x) - self.origin).unwrap_or(idle);
        let mut xs: Vec<f32> = (0..)
            .map(|k| left + SAMPLE * k as f32)
            .take_while(|&x| x < right)
            .collect();
        xs.push(right);
        xs.extend(
            points[self.seen(points, (left, right))]
                .iter()
                .map(|p| (self.x_of)(self.origin + p.beat))
                .filter(|&x| x > left && x < right),
        );
        xs.sort_by(f32::total_cmp);
        xs.into_iter().map(|x| (x, self.y(value(x)))).collect()
    }

    /// The points from a little before `left` to a little after `right`; the rest does not
    /// show.
    pub fn seen(&self, points: &[AutoPoint], (left, right): (f32, f32)) -> std::ops::Range<usize> {
        let from = (self.beat_of)(left - 1.0) - self.origin;
        let to = (self.beat_of)(right + 1.0) - self.origin;
        let first = points.partition_point(|p| p.beat < from);
        first..points.partition_point(|p| p.beat <= to).max(first)
    }
}

/// The points without the one under `at`: a double or right click.
pub fn removed(points: &[AutoPoint], scale: &Scale, at: (f32, f32)) -> Option<Vec<AutoPoint>> {
    let i = scale.near(points, at)?;
    let mut new = points.to_vec();
    new.remove(i);
    Some(new)
}

fn add(new: &mut Vec<AutoPoint>, scale: &Scale, at: (f32, f32)) -> usize {
    let (beat, value) = scale.read(at);
    let i = new.partition_point(|p| p.beat <= beat);
    new.insert(i, AutoPoint::new(beat, value));
    i
}

/// The points with a new one at `at`: a click on a lane where there is none.
pub fn clicked(points: &[AutoPoint], scale: &Scale, at: (f32, f32)) -> Option<Vec<AutoPoint>> {
    if scale.near(points, at).is_some() || points.len() >= MAX_AUTO_POINTS {
        return None;
    }
    let mut new = points.to_vec();
    add(&mut new, scale, at);
    Some(new)
}

/// What a drag from `from` holds: the point there, or a new one. Returns the points and the
/// index of the one held.
pub fn grabbed(
    points: &[AutoPoint],
    scale: &Scale,
    from: (f32, f32),
) -> Option<(Vec<AutoPoint>, usize)> {
    let mut new = points.to_vec();
    let index = match scale.near(points, from) {
        Some(i) => i,
        None if points.len() < MAX_AUTO_POINTS => add(&mut new, scale, from),
        None => return None,
    };
    Some((new, index))
}

/// The points with the held one at `beat` and `value`. It stays between its neighbours.
pub fn dragged(
    points: &[AutoPoint],
    index: usize,
    (beat, value): (f64, f32),
) -> Option<Vec<AutoPoint>> {
    if index >= points.len() {
        return None;
    }
    let lo = index.checked_sub(1).map_or(0.0, |i| points[i].beat);
    let hi = points.get(index + 1).map_or(f64::MAX, |p| p.beat);
    let mut new = points.to_vec();
    new[index].beat = beat.clamp(lo, hi.max(lo));
    new[index].value = value;
    Some(new)
}

/// Writes an edited lane of track `track`, or of one of its regions.
pub fn write(
    p: &mut Project,
    track: usize,
    region: Option<usize>,
    target: AutoTarget,
    mut new: Vec<AutoPoint>,
) {
    match region {
        None => {
            let Some(t) = p.tracks.get_mut(track) else {
                return;
            };
            *t.auto.lane_mut(target) = new;
            t.auto.prune();
            // Drawing automation makes the track play it, as in Logic.
            if t.auto.mode == AutoMode::Off {
                t.auto.mode = AutoMode::Read;
            }
        }
        Some(r) => {
            let Some(len) = p
                .tracks
                .get(track)
                .and_then(|t| t.regions.get(r))
                .map(|r| p.region_len_beats(r))
            else {
                return;
            };
            for point in &mut new {
                point.beat = point.beat.min(len);
            }
            let auto = &mut p.tracks[track].regions[r].auto;
            *auto.lane_mut(target) = new;
            auto.prune();
        }
    }
}

/// The points of the lane of `target` of track `track`, or of its region `region`.
pub fn points(
    p: &Project,
    track: usize,
    region: Option<usize>,
    target: AutoTarget,
) -> &[AutoPoint] {
    let Some(t) = p.tracks.get(track) else {
        return &[];
    };
    match region {
        None => t.auto.lane(target),
        Some(r) => t.regions.get(r).map_or(&[], |r| r.auto.lane(target)),
    }
}

/// A list of parameters, each with its name.
pub type Named = Vec<(String, AutoTarget)>;

/// What a lane's chooser offers: the strip's own lanes, then a submenu for the instrument's
/// parameters and one for each effect's.
pub struct Choices {
    pub strip: Named,
    pub instrument: Option<(String, Named)>,
    pub inserts: Vec<(String, Named)>,
}

pub fn choices(t: &Track) -> Choices {
    let mut strip = vec![
        (tr("Volume").to_string(), AutoTarget::Volume),
        (tr("Pan").to_string(), AutoTarget::Pan),
    ];
    for (label, target) in crate::atmos::lane_choices(t) {
        strip.push((label.to_string(), target));
    }
    for (slot, send) in t.sends.iter().enumerate() {
        if send.bus.is_some() {
            let target = AutoTarget::Send { slot: slot as u8 };
            strip.push((trf("Send {}", &[&(slot + 1)]), target));
        }
    }
    let instrument = crate::hosted_plugins::info(t.hosted_instrument).and_then(|info| {
        let params: Named = prowave_document::instrument_automation::targets(t)
            .filter_map(|target| match target {
                AutoTarget::Instrument { param } => {
                    let name = crate::hosted_plugins::param_name(t.hosted_instrument, param.into());
                    Some((name, target))
                }
                _ => None,
            })
            .collect();
        (!params.is_empty()).then(|| (info.name.to_string(), params))
    });
    let inserts = t
        .inserts
        .iter()
        .enumerate()
        .filter(|(_, insert)| insert.hosted == 0)
        .map(|(slot, insert)| {
            let params = insert
                .kind
                .params()
                .iter()
                .enumerate()
                .map(|(param, info)| {
                    let target = AutoTarget::Fx {
                        slot: slot as u8,
                        param: param as u8,
                    };
                    (info.name.to_string(), target)
                })
                .collect();
            (insert.name().to_string(), params)
        })
        .collect();
    Choices {
        strip,
        instrument,
        inserts,
    }
}

/// The name the chooser of track `t`'s lane shows.
pub fn shown_label(t: &Track) -> String {
    lane_label(t, t.auto.shown)
}

pub fn enabled(label: &str, _p: &Project, s: &ViewState) -> bool {
    match label {
        "Hide All Automation" => {
            s.auto_lanes.shown.is_some() || s.mixer.auto_editor.track.is_some()
        }
        _ => true,
    }
}

pub fn checked(label: &str, _p: &Project, s: &ViewState) -> bool {
    match label {
        "Show Track Automation" => s.auto_lanes.shown == Some(LaneKind::Track),
        "Show Region Automation" => s.auto_lanes.shown == Some(LaneKind::Region),
        _ => false,
    }
}

pub fn apply(label: &str, _p: &mut Project, s: &mut ViewState) {
    let toggle = |shown: Option<LaneKind>, kind| (shown != Some(kind)).then_some(kind);
    s.auto_lanes.drag = None;
    match label {
        "Show Track Automation" => {
            s.auto_lanes.shown = toggle(s.auto_lanes.shown, LaneKind::Track);
        }
        "Show Region Automation" => {
            s.auto_lanes.shown = toggle(s.auto_lanes.shown, LaneKind::Region);
        }
        _ => {
            s.auto_lanes.shown = None;
            s.mixer.auto_editor.track = None;
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests;
