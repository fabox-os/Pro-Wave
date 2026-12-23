//! View > Show Performers: who plays by themselves in the song. A row for every track with
//! Session Player regions (the Drummer) and for every Aria singer; choosing one selects its
//! region and opens its editor.
use crate::editor_pane;
use crate::editor_pane::Pane;
use crate::menu_features::Feature;

const LABELS: &[&str] = &["Show Performers"];

pub const FEATURE: Feature = Feature {
    labels: LABELS,
    checkable: LABELS,
    checked: |_, _, s| editor_pane::docked(s, Pane::Performers),
    apply: |_, _, s| editor_pane::toggle(s, Pane::Performers),
    ..Feature::NONE
};
