//! What key commands remember between presses: nothing of it is saved with the project.
use super::step_input::StepInput;
use crate::keys::command::Scope;
use std::collections::HashMap;
use std::path::PathBuf;

#[derive(Default)]
pub(crate) struct Memory {
    /// The editor last clicked.
    pub focus: Option<Scope>,
    pub step_input: StepInput,
    /// The note the step input window is sounding, and until when.
    pub sounding: Option<(u8, f64)>,
    /// The tracks Clear Solo switched off, for Recall.
    pub solos: Vec<usize>,
    /// The loudness curves read for the transient commands.
    pub strength: HashMap<PathBuf, Vec<f32>>,
    pub nudge: Nudge,
    /// The Step Sequencer's cursor and the row Copy Row took.
    pub step: StepCursor,
    /// Where a selection of steps started (Shift with the arrows or the pointer).
    pub step_anchor: Option<StepCursor>,
    pub row: Option<crate::pattern::PatternRow>,
    /// How many times values were randomized, so each time gives others.
    pub random: u32,
    /// Save as Zoom 1 to 3: the bar width and row height.
    pub zooms: [Option<(f32, f32)>; 3],
    /// The first digit of a two-digit screenset number, waiting for the second.
    pub screenset_tens: Option<u8>,
    pub copied_screenset: Option<crate::model::Layout>,
    /// The pad a Drum Machine command is playing, and until when (none before the next frame).
    pub pad_preview: Option<(u8, Option<f64>)>,
    /// The stored views of the Tracks area, and the one gone to last.
    pub snapshots: Vec<super::navigate::Snapshot>,
    pub snapshot_at: Option<usize>,
    /// The window asking for a name or a number.
    pub naming: Option<super::naming::Naming>,
}

/// What the nudge commands move by.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub(crate) enum Nudge {
    Bar,
    #[default]
    Beat,
    Division,
    Tick,
    Frame,
    HalfFrame,
    Sample,
    Ms1,
    Ms10,
}

/// The step the Step Sequencer's key commands act on.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub(crate) struct StepCursor {
    pub row: usize,
    pub step: usize,
}
