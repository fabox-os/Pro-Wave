//! Window > Mixer (Logic: Open Mixer, ⌘2): the Mixer in a window of its own, which can go to
//! another screen while the main window shows the tracks and an editor. It is the same Mixer,
//! with its own horizontal scroll. Where the system has no separate windows it floats inside
//! the main one.
use crate::keys::Key;
use crate::keys::Modifiers;
use crate::keys::Shortcut;
use crate::menu_features::Feature;

const LABELS: &[&str] = &["Mixer"];

pub const FEATURE: Feature = Feature {
    labels: LABELS,
    checkable: LABELS,
    checked: |_, _, s| s.mixer_window.open,
    apply: |_, _, s| s.mixer_window.open = !s.mixer_window.open,
    shortcut: |_| Some(Shortcut::new(Modifiers::COMMAND, Key::Num2)),
    ..Feature::NONE
};

#[derive(Default)]
pub struct State {
    pub open: bool,
    pub scroll_x: f32,
}
