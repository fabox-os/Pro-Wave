//! View > Show Session Player: the editor of the selected Session Player region (Pro Wave has
//! the Drummer), docked where the Piano Roll is.
use crate::editor_pane;
use crate::editor_pane::Pane;
use crate::menu_features::Feature;

const LABELS: &[&str] = &["Show Session Player"];

pub const FEATURE: Feature = Feature {
    labels: LABELS,
    checkable: LABELS,
    checked: |_, _, s| editor_pane::docked(s, Pane::Session),
    apply: |_, _, s| editor_pane::toggle(s, Pane::Session),
    ..Feature::NONE
};
