//! View > Show Smart Controls (B): eight knobs over the selected track's instrument, effects
//! and channel strip, or the Stereo Out's, docked where the Piano Roll is. What each knob moves
//! is in [`crate::smart_targets`]; the mapping view is [`crate::smart_mapping`].
use crate::editor_pane;
use crate::editor_pane::Pane;
use crate::keys::Key;
use crate::keys::Modifiers;
use crate::keys::Shortcut;
use crate::menu_features::Feature;
use crate::menu_features::WindowId;

const LABELS: &[&str] = &["Show Smart Controls"];

pub const FEATURE: Feature = Feature {
    labels: LABELS,
    checkable: LABELS,
    checked: |_, _, s| editor_pane::docked(s, Pane::SmartControls),
    apply: |_, _, s| editor_pane::toggle(s, Pane::SmartControls),
    // Logic's key command for Smart Controls.
    shortcut: |_| Some(Shortcut::new(Modifiers::NONE, Key::B)),
    // Learn also listens while the plug-in windows are used and the pane is hidden.
    window: Some(WindowId::SmartControls),
    ..Feature::NONE
};

#[derive(Default)]
pub struct SmartState {
    /// The Stereo Out's controls are shown instead of the selected track's.
    pub master: bool,
    /// The mapping view is open under the knobs.
    pub mapping: bool,
    /// The knob the mapping view edits.
    pub knob: usize,
    pub learn: Option<crate::smart_mapping::Learn>,
    /// The knob being turned and where it stands.
    pub drag: Option<(usize, f32)>,
}
