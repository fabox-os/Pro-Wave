//! The MIDI Transform window (Piano Roll > Functions > MIDI Transform…): pick which notes of
//! the region (ranges of pitch, velocity, length, position and MPE channel) and what to do to
//! each thing a note has, then Apply. It works on the selected notes, or on all of them when
//! none is selected, and one Undo takes it back. A setting can be kept as your own preset.
use crate::transform::Preset;
use crate::transform::Transform;
use crate::transform_presets::OwnPresets;

/// What the window remembers.
pub struct TransformView {
    pub open: bool,
    pub t: Transform,
    pub own: OwnPresets,
    /// The name typed for the next preset to save.
    pub name: String,
    /// Changes with every Apply, so a randomizing transform gives another take each time.
    pub seed: u32,
}

impl Default for TransformView {
    fn default() -> Self {
        Self {
            open: false,
            t: Preset::Transpose.transform(),
            own: OwnPresets::default(),
            name: String::new(),
            seed: 1,
        }
    }
}

impl TransformView {
    /// Opens the window with a ready-made transform, or as it was left (`None`).
    pub fn open_with(&mut self, preset: Option<Preset>) {
        if let Some(p) = preset {
            self.t = p.transform();
        }
        self.open = true;
    }
}
