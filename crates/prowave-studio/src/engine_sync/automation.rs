//! The automation lanes the engine plays.
use super::lane_offset;
use crate::model::AutoTarget;
pub use crate::model::Project;
use prowave_engine::AutoLane;
use prowave_engine::MAX_TRACKS;

/// The lanes the engine should have for the project's automation.
pub fn automation_lanes(p: &Project) -> Vec<AutoLane> {
    let mut lanes = Vec::new();
    for (i, t) in p.tracks.iter().enumerate().take(MAX_TRACKS) {
        for (target, points, follow) in crate::region_automation::lanes_of(p, t) {
            lanes.push(
                AutoLane {
                    track: i as u16,
                    target,
                    follow,
                    offset: lane_offset(p, i, target),
                    points: points.into_owned(),
                }
                .sanitized(),
            );
        }
    }
    lanes
}

/// Whether `sent` is what [`automation_lanes`] would make, without copying the tracks' own
/// lanes (it runs every frame, and a long recording has many points).
pub fn automation_unchanged(p: &Project, sent: &[AutoLane]) -> bool {
    let mut it = sent.iter();
    for (i, t) in p.tracks.iter().enumerate().take(MAX_TRACKS) {
        for (target, points, follow) in crate::region_automation::lanes_of(p, t) {
            let Some(lane) = it.next() else {
                return false;
            };
            let (lo, hi) = crate::model::Automation::range(target);
            let (lo, hi) = match target {
                AutoTarget::Volume => (-96.0f32.max(lo), hi),
                _ => (lo, hi),
            };
            if lane.track as usize != i
                || lane.target != target
                || lane.follow != follow
                || lane.offset != lane_offset(p, i, target)
                || lane.points.len() != points.len().min(prowave_engine::MAX_AUTO_POINTS)
                || !lane.points.iter().zip(points.iter()).all(|(a, b)| {
                    a.beat == b.beat
                        && a.value == b.value.clamp(lo, hi)
                        && a.curve == b.curve
                        && a.handles == b.handles.map(prowave_engine::Handles::sanitized)
                })
            {
                return false;
            }
        }
    }
    it.next().is_none()
}
