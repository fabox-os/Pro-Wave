//! View > Show Step Sequencer (docked) and Window > Step Sequencer (its own window): the grid
//! of the selected Pattern region, drawn by [`crate::step_editor`].
use crate::editor_pane;
use crate::editor_pane::Pane;
use crate::menu_features::Feature;
use crate::menu_features::WindowId;

const LABELS: &[&str] = &["Show Step Sequencer", "Step Sequencer"];

pub const FEATURE: Feature = Feature {
    labels: LABELS,
    checkable: &["Show Step Sequencer"],
    checked: |_, _, s| editor_pane::docked(s, Pane::Steps),
    apply: |label, _, s| {
        if label == "Step Sequencer" {
            editor_pane::open_window(s, Pane::Steps);
        } else {
            editor_pane::toggle(s, Pane::Steps);
        }
    },
    window: Some(WindowId::StepEditor),
    ..Feature::NONE
};

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests;
