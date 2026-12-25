//! Window > Step Editor (Logic Pro: the Step Editor): the selected MIDI region as lanes of
//! sixteenth steps. A note lane holds one pitch and shows velocities; a controller lane shows
//! values. A click or drag sets a step, the right button clears it.
use crate::menu_features::Feature;
use crate::menu_features::WindowId;
use crate::model::Region;
use crate::model::PITCH_BEND;
use crate::piano_ops;

pub mod cells;
pub mod ops;
pub use cells::*;

/// Beats in a step.
pub const STEP: f32 = 0.25;
const MOST_LANES: usize = 64;

const LABELS: &[&str] = &["Step Editor"];

pub const FEATURE: Feature = Feature {
    labels: LABELS,
    apply: |_, _, s| s.step_lanes.open = true,
    window: Some(WindowId::StepLanes),
    ..Feature::NONE
};

/// One lane: the notes of a pitch, or a controller.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lane {
    Note(u8),
    Control(u8),
}

#[derive(Default)]
pub struct StepLanes {
    pub open: bool,
    /// The lanes of the region on show.
    pub lanes: Vec<Lane>,
    pub shown_for: Option<(usize, usize)>,
    /// The lane the key commands work on.
    pub selected: usize,
    /// Copy Lane's events, and the lane they came from.
    pub copied: Option<ops::Copied>,
    /// Lanes appear by themselves for the pitches and controllers the region gets.
    pub auto_define: bool,
}

/// The lanes a region starts with: a lane for each pitch and controller it uses.
pub fn lanes_of(r: &Region) -> Vec<Lane> {
    let mut pitches: Vec<u8> = r.notes.iter().map(|n| n.pitch).collect();
    pitches.sort_unstable_by(|a, b| b.cmp(a));
    pitches.dedup();
    let mut nums: Vec<u8> = r
        .controls
        .iter()
        .filter(|c| c.num < 120 || c.num == PITCH_BEND)
        .map(|c| c.num)
        .collect();
    nums.sort_unstable();
    nums.dedup();
    let mut lanes: Vec<Lane> = pitches.into_iter().map(Lane::Note).collect();
    lanes.extend(nums.into_iter().map(Lane::Control));
    lanes.truncate(MOST_LANES);
    if lanes.is_empty() {
        lanes = vec![Lane::Note(60), Lane::Control(7)];
    }
    lanes
}

/// The most a lane's value can be.
pub fn most(lane: Lane) -> u16 {
    match lane {
        Lane::Note(_) => 127,
        Lane::Control(num) => piano_ops::most(num),
    }
}

pub fn add_lane(lanes: &mut Vec<Lane>, lane: Lane) {
    if !lanes.contains(&lane) && lanes.len() < MOST_LANES {
        lanes.push(lane);
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests;
