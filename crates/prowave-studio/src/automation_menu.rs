//! Mix > Create Automation (points at the region borders) and Mix > Convert Automation (track
//! automation to region automation and back), as in Logic Pro. Both work on the selected
//! regions; Convert takes all the regions of a selected track that has none selected.
//! "Visible" is the lane the track shows, "All" every parameter it automates.
use crate::automation_lanes::LaneKind;
use crate::menu_features::Feature;
use crate::model::AutoMode;
use crate::model::AutoPoint;
use crate::model::AutoTarget;
pub use crate::model::Project;
use crate::model::Track;
use crate::region_automation::merged;
use crate::region_automation::region_targets;
use crate::region_automation::slice;
use crate::region_automation::static_value;
use crate::ViewState;
use prowave_engine::lane_value;
use prowave_engine::MAX_AUTO_POINTS;

pub const FEATURE: Feature = Feature {
    labels: LABELS,
    enabled,
    apply,
    ..Feature::NONE
};

const LABELS: &[&str] = &[
    "Create 1 Automation Point at Region Borders",
    "Create 2 Automation Points at Region Borders",
    "Convert Visible Track Automation to Region Automation",
    "Convert Visible Region Automation to Track Automation",
    "Convert All Track Automation to Region Automation",
    "Convert All Region Automation to Track Automation",
];

/// How far the outer point of a pair is from the region border, in quarter notes.
const PAIR_GAP: f64 = 1.0 / 16.0;

#[derive(Clone, Copy, PartialEq)]
enum Which {
    Visible,
    All,
}

/// The selected tracks, each with the regions a conversion works on: its selected ones, or all
/// of them when it has none selected.
fn scope(p: &Project, s: &ViewState) -> Vec<(usize, Vec<usize>)> {
    let selected = s.tracks.selection();
    s.tracks
        .selected_tracks(p)
        .into_iter()
        .map(|t| {
            let mut regions: Vec<usize> = selected
                .iter()
                .filter(|&&(track, _)| track == t)
                .map(|&(_, r)| r)
                .collect();
            if regions.is_empty() {
                regions = (0..p.tracks[t].regions.len()).collect();
            }
            (t, regions)
        })
        .filter(|(_, regions)| !regions.is_empty())
        .collect()
}

fn track_targets(t: &Track, which: Which) -> Vec<AutoTarget> {
    t.auto
        .lanes()
        .filter(|(target, points)| {
            !points.is_empty() && (which == Which::All || *target == t.auto.shown)
        })
        .map(|(target, _)| target)
        .collect()
}

fn in_regions_targets(t: &Track, regions: &[usize], which: Which) -> Vec<AutoTarget> {
    region_targets(t)
        .into_iter()
        .filter(|&target| which == Which::All || target == t.auto.shown)
        .filter(|&target| {
            regions
                .iter()
                .any(|&r| !t.regions[r].auto.lane(target).is_empty())
        })
        .collect()
}

fn enabled(label: &str, p: &Project, s: &ViewState) -> bool {
    let to_region = |which| {
        scope(p, s)
            .iter()
            .any(|(t, _)| !track_targets(&p.tracks[*t], which).is_empty())
    };
    let to_track = |which| {
        scope(p, s)
            .iter()
            .any(|(t, regions)| !in_regions_targets(&p.tracks[*t], regions, which).is_empty())
    };
    match label {
        "Create 1 Automation Point at Region Borders"
        | "Create 2 Automation Points at Region Borders" => !s.tracks.selection().is_empty(),
        "Convert Visible Track Automation to Region Automation" => to_region(Which::Visible),
        "Convert All Track Automation to Region Automation" => to_region(Which::All),
        "Convert Visible Region Automation to Track Automation" => to_track(Which::Visible),
        _ => to_track(Which::All),
    }
}

fn apply(label: &str, p: &mut Project, s: &mut ViewState) {
    match label {
        "Create 1 Automation Point at Region Borders" => create_points(p, s, false),
        "Create 2 Automation Points at Region Borders" => create_points(p, s, true),
        "Convert Visible Track Automation to Region Automation" => {
            to_region(p, s, Which::Visible);
        }
        "Convert All Track Automation to Region Automation" => to_region(p, s, Which::All),
        "Convert Visible Region Automation to Track Automation" => {
            to_track(p, s, Which::Visible);
        }
        _ => to_track(p, s, Which::All),
    }
}

/// Puts a point at `beat`, taking the place of one already there.
fn put_point(points: &mut Vec<AutoPoint>, beat: f64, value: f32) {
    points.retain(|p| (p.beat - beat).abs() > 1e-6);
    let at = points.partition_point(|p| p.beat < beat);
    if points.len() < MAX_AUTO_POINTS {
        points.insert(at, AutoPoint::new(beat, value));
    }
}

/// Points at both borders of every selected region, on the lane its track shows, holding the
/// value the control has there now: one at each border, or a pair (one outside, one inside)
/// so the region's level can be dragged as a step.
fn create_points(p: &mut Project, s: &mut ViewState, pairs: bool) {
    let regions = s.tracks.selection();
    create_points_at(p, s, &regions, pairs);
}

/// Points at `start` and `end` on the lane track `ti` shows, one each or a pair each.
pub fn points_at_borders(p: &mut Project, ti: usize, (start, end): (f64, f64), pairs: bool) {
    let Some(track) = p.tracks.get(ti) else {
        return;
    };
    let target = track.auto.shown;
    let base = static_value(track, target);
    let lane = track.auto.lane(target).to_vec();
    let at = |beat: f64| lane_value(&lane, beat).unwrap_or(base);
    let mut new: Vec<(f64, f32)> = vec![(start, at(start)), (end, at(end))];
    if pairs {
        if start >= PAIR_GAP {
            new.push((start - PAIR_GAP, at(start - PAIR_GAP)));
        }
        new.push((end + PAIR_GAP, at(end + PAIR_GAP)));
    }
    let t = &mut p.tracks[ti];
    let points = t.auto.lane_mut(target);
    for (beat, value) in new {
        put_point(points, beat, value);
    }
    if t.auto.mode == AutoMode::Off {
        t.auto.mode = AutoMode::Read;
    }
}

/// Create Automation Points at the borders of `regions`.
pub fn create_points_at(
    p: &mut Project,
    s: &mut ViewState,
    regions: &[(usize, usize)],
    pairs: bool,
) {
    for &(ti, ri) in regions {
        let Some(r) = p.tracks.get(ti).and_then(|t| t.regions.get(ri)) else {
            continue;
        };
        let (start, end) = (p.region_start_beats(r), p.region_end_beats(r));
        points_at_borders(p, ti, (start, end), pairs);
    }
    // The points are on the track's lanes: show them.
    s.auto_lanes.shown = Some(LaneKind::Track);
}

fn to_region(p: &mut Project, s: &mut ViewState, which: Which) {
    for (ti, regions) in scope(p, s) {
        for target in track_targets(&p.tracks[ti], which) {
            let original = p.tracks[ti].auto.lane(target).to_vec();
            let base = static_value(&p.tracks[ti], target);
            let mut left = original.clone();
            let mut spans = Vec::new();
            for &ri in &regions {
                let r = &p.tracks[ti].regions[ri];
                let (start, end) = (p.region_start_beats(r), p.region_end_beats(r));
                let own: Vec<AutoPoint> = slice(&original, base, start, end)
                    .into_iter()
                    .map(|x| AutoPoint {
                        beat: x.beat - start,
                        ..x
                    })
                    .collect();
                *p.tracks[ti].regions[ri].auto.lane_mut(target) = own;
                spans.push((start, end));
                let mut cut = slice(&left, base, 0.0, start);
                cut.extend(slice(&left, base, end, f64::INFINITY));
                left = cut;
            }
            // When every point was inside the regions, the whole lane has moved into them.
            let outside = original
                .iter()
                .any(|x| !spans.iter().any(|&(a, b)| x.beat >= a && x.beat <= b));
            if !outside {
                left.clear();
            }
            *p.tracks[ti].auto.lane_mut(target) = left;
        }
        p.tracks[ti].auto.prune();
    }
    s.auto_lanes.shown = Some(LaneKind::Region);
}

fn to_track(p: &mut Project, s: &mut ViewState, which: Which) {
    for (ti, regions) in scope(p, s) {
        for target in in_regions_targets(&p.tracks[ti], &regions, which) {
            let t = &p.tracks[ti];
            let points = merged(
                p,
                t,
                target,
                t.auto.lane(target),
                static_value(t, target),
                |r| regions.contains(&r),
            );
            let t = &mut p.tracks[ti];
            *t.auto.lane_mut(target) = points;
            for &ri in &regions {
                t.regions[ri].auto.lanes.retain(|l| l.target != target);
            }
            if t.auto.mode == AutoMode::Off {
                t.auto.mode = AutoMode::Read;
            }
        }
    }
    s.auto_lanes.shown = Some(LaneKind::Track);
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    /// The demo with its first track selected and a pan ramp over the first four bars.
    fn project() -> (Project, ViewState) {
        let mut p = Project::demo();
        p.selected_track = 0;
        p.tracks[0].auto.mode = AutoMode::Read;
        p.tracks[0].auto.shown = AutoTarget::Pan;
        p.tracks[0].auto.pan = vec![AutoPoint::new(0.0, -1.0), AutoPoint::new(16.0, 1.0)];
        let mut s = ViewState::new();
        s.tracks.select_only(0, 0);
        (p, s)
    }

    /// What the engine plays on track 0's pan at `beat`.
    fn heard(p: &Project, beat: f64) -> f32 {
        let t = &p.tracks[0];
        let lane = crate::region_automation::lanes_of(p, t)
            .find(|(target, ..)| *target == AutoTarget::Pan)
            .map(|(_, points, _)| points.into_owned());
        lane.and_then(|l| lane_value(&l, beat)).unwrap_or(t.pan)
    }

    #[test]
    fn points_at_the_borders_hold_the_values_that_played_there() {
        let (mut p, mut s) = project();
        let r = &p.tracks[0].regions[0];
        let (start, end) = (p.region_start_beats(r), p.region_end_beats(r));
        let before = [heard(&p, start), heard(&p, end)];
        apply(
            "Create 2 Automation Points at Region Borders",
            &mut p,
            &mut s,
        );
        let beats: Vec<f64> = p.tracks[0].auto.pan.iter().map(|x| x.beat).collect();
        assert!(beats.contains(&start) && beats.contains(&end));
        assert!(beats.contains(&(end + PAIR_GAP)));
        assert!((heard(&p, start) - before[0]).abs() < 1e-4);
        assert!((heard(&p, end) - before[1]).abs() < 1e-4);
        assert_eq!(s.auto_lanes.shown, Some(LaneKind::Track));
    }

    #[test]
    fn converting_to_region_automation_and_back_keeps_what_is_heard() {
        let (mut p, mut s) = project();
        let at = [0.5, 3.0, 7.5];
        let before: Vec<f32> = at.iter().map(|&b| heard(&p, b)).collect();
        let to_region = "Convert Visible Track Automation to Region Automation";
        assert!(enabled(to_region, &p, &s));
        apply(to_region, &mut p, &mut s);
        assert!(!p.tracks[0].regions[0].auto.is_empty());
        let close = |p: &Project| {
            at.iter()
                .zip(&before)
                .all(|(&b, &v)| (heard(p, b) - v).abs() < 1e-3)
        };
        assert!(close(&p), "region automation plays the same curve");

        let to_track = "Convert Visible Region Automation to Track Automation";
        assert!(enabled(to_track, &p, &s));
        apply(to_track, &mut p, &mut s);
        assert!(p.tracks[0].regions[0].auto.is_empty());
        assert!(close(&p), "and back on the track it still does");
    }

    #[test]
    fn region_automation_moves_with_its_region() {
        let (mut p, mut s) = project();
        apply(
            "Convert All Track Automation to Region Automation",
            &mut p,
            &mut s,
        );
        let start = p.region_start_beats(&p.tracks[0].regions[0]);
        let before = heard(&p, start + 1.0);
        p.tracks[0].regions[0].start_bar += 8.0;
        let moved = p.region_start_beats(&p.tracks[0].regions[0]);
        assert!((heard(&p, moved + 1.0) - before).abs() < 1e-4);
    }
}
