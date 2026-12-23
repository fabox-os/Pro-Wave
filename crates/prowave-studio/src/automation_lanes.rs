//! View > Show Track Automation / Show Region Automation / Hide All Automation: automation lanes
//! drawn over the tracks, as in Logic Pro. A click on a lane adds a point, a drag moves it, a
//! double-click or a right-click removes it. Track lanes belong to the track; region lanes to
//! the region under the pointer, with beats counted from its start.
use crate::automation_select;
use crate::automation_select::LaneTool;
use crate::menu_features::Feature;
pub use crate::model::Project;
use crate::ViewState;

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
