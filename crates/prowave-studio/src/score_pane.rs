//! View > Show Score Editor (docked) and Window > Score Editor (its own window): the notation
//! of the selected MIDI region, drawn by [`crate::score`].
use crate::editor_pane;
use crate::editor_pane::Pane;
use crate::keys::Key;
use crate::keys::Modifiers;
use crate::keys::Shortcut;
use crate::menu_features::Feature;
use crate::menu_features::WindowId;

const LABELS: &[&str] = &["Show Score Editor", "Score Editor"];

pub const FEATURE: Feature = Feature {
    labels: LABELS,
    checkable: &["Show Score Editor"],
    checked: |_, _, s| editor_pane::docked(s, Pane::Score),
    apply: |label, _, s| {
        if label == "Score Editor" {
            editor_pane::open_window(s, Pane::Score);
        } else {
            editor_pane::toggle(s, Pane::Score);
        }
    },
    // Logic's key command for the Score Editor.
    shortcut: |label| {
        (label == "Show Score Editor").then_some(Shortcut::new(Modifiers::NONE, Key::N))
    },
    window: Some(WindowId::Score),
    ..Feature::NONE
};
