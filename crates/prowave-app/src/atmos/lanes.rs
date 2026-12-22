//! The automation of a track's place in the room: its three lanes are moved and written
//! together, as one puck.

use crate::i18n::tr;
use crate::model::{AutoMode, AutoTarget, Track};
use prowave_engine::spatial::axis_range;

/// Points closer than this (in beats) are written as one unless the puck moves.
const WRITE_STEP: f64 = 0.125;

pub(crate) fn axis_label(axis: u8) -> &'static str {
    match axis {
        0 => tr("Position X"),
        1 => tr("Position Y"),
        _ => tr("Elevation"),
    }
}

/// A value of an axis as the panner and the lanes show it: "L 50", "F 100", "25 %".
pub(crate) fn axis_text(axis: u8, v: f32) -> String {
    let percent = (v.abs() * 100.0).round() as i32;
    if axis == 2 {
        return format!("{percent} %");
    }
    let side = match (axis, v > 0.0) {
        (0, true) => "R",
        (0, false) => "L",
        (_, true) => "F",
        (_, false) => "B",
    };
    if percent == 0 {
        "0".to_string()
    } else {
        format!("{side} {percent}")
    }
}

pub(crate) fn set_axis(t: &mut Track, axis: u8, value: f32) {
    let axis = usize::from(axis).min(2);
    let (lo, hi) = axis_range(axis);
    if value.is_finite() {
        t.params.spatial.position[axis] = value.clamp(lo, hi);
    }
}

/// The position lanes a placed track's automation can show.
pub(crate) fn lane_choices(t: &Track) -> impl Iterator<Item = (&'static str, AutoTarget)> {
    let placed = t.params.spatial.role != prowave_engine::spatial::Role::Stereo;
    (0..3u8)
        .filter(move |_| placed)
        .map(|axis| (axis_label(axis), AutoTarget::Position { axis }))
}

/// The puck was moved to `position`. In Touch and Latch it is now held: the track stops
/// playing its three lanes and writes them.
pub(crate) fn move_puck(t: &mut Track, position: [f32; 3]) {
    for (axis, v) in position.into_iter().enumerate() {
        set_axis(t, axis as u8, v);
    }
    if matches!(t.auto.mode, AutoMode::Touch | AutoMode::Latch) {
        t.auto.held = Some(AutoTarget::Position { axis: 0 });
    }
}

/// Writes where the puck is at `beat` into the three lanes: what lay between the last write
/// of this pass and `beat` is replaced. Writes close together are skipped unless the puck
/// moved, or `force` (the end of a pass).
pub(crate) fn write_position(t: &mut Track, beat: f64, force: bool) {
    if !beat.is_finite() || beat < 0.0 {
        return;
    }
    let now = t.params.spatial.position;
    if let Some((last, was)) = t.auto.spatial_last.filter(|(b, _)| beat >= *b) {
        let moved = now.iter().zip(was).any(|(a, b)| (a - b).abs() >= 0.01);
        if !force && beat - last < WRITE_STEP && !moved {
            return;
        }
        for lane in &mut t.auto.spatial {
            lane.retain(|p| p.beat <= last || p.beat > beat);
        }
    }
    for (axis, v) in now.into_iter().enumerate() {
        t.auto
            .set_point(AutoTarget::Position { axis: axis as u8 }, beat, v);
    }
    t.auto.spatial_last = Some((beat, now));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Project;

    #[test]
    fn a_touched_puck_writes_all_three_lanes_and_holds_them() {
        let mut p = Project::demo();
        let t = &mut p.tracks[0];
        t.auto.mode = AutoMode::Touch;
        move_puck(t, [0.5, -0.5, 0.25]);
        write_position(t, 1.0, false);
        move_puck(t, [1.0, -0.5, 2.0]);
        write_position(t, 2.0, false);
        for axis in 0..3 {
            let target = AutoTarget::Position { axis };
            assert_eq!(t.auto.lane(target).len(), 2, "{axis}");
            assert!(!t.auto.follows(target), "{axis}");
        }
        assert_eq!(t.auto.lane(AutoTarget::Position { axis: 0 })[1].value, 1.0);
        assert_eq!(t.auto.lane(AutoTarget::Position { axis: 2 })[1].value, 1.0);
        crate::automation::released(t, AutoTarget::Position { axis: 0 }, 3.0, true);
        assert!(t.auto.follows(AutoTarget::Position { axis: 1 }));
        assert_eq!(t.auto.lane(AutoTarget::Position { axis: 1 }).len(), 3);
    }

    #[test]
    fn values_read_as_sides() {
        assert_eq!(axis_text(0, -0.5), "L 50");
        assert_eq!(axis_text(1, 1.0), "F 100");
        assert_eq!(axis_text(2, 0.25), "25 %");
        assert_eq!(axis_text(1, 0.0), "0");
    }

    #[test]
    fn a_placed_track_offers_its_position_lanes() {
        let mut p = Project::demo();
        let t = &mut p.tracks[0];
        assert_eq!(lane_choices(t).count(), 0);
        t.params.spatial.role = prowave_engine::spatial::Role::Object;
        let got: Vec<_> = lane_choices(t).map(|c| c.1).collect();
        assert_eq!(got.len(), 3);
        assert_eq!(got[2], AutoTarget::Position { axis: 2 });
    }
}
