//! The pattern grid: a row of steps for each pitch (with its value lanes when they are shown),
//! the playhead, the selection and the pointer's gestures.
use super::values::EditMode;
use crate::ViewState;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Gesture {
    /// Switching steps on as the pointer crosses them.
    Paint,
    /// Switching steps off.
    Erase,
    /// Pressed on a step that is on: a drag sets its velocity, a click switches it off.
    Velocity {
        row: usize,
        step: usize,
        from_y: f32,
        moved: bool,
    },
    /// Dragging a step's value by height, in its row (`sub`: in a value lane).
    Value {
        row: usize,
        step: usize,
        mode: EditMode,
        sub: Option<usize>,
    },
}

/// The steps selected: from the anchor to the cursor, or the cursor alone.
pub fn selected(s: &ViewState) -> ((usize, usize), (usize, usize)) {
    let at = s.key_commands.memory.step;
    let from = s.key_commands.memory.step_anchor.unwrap_or(at);
    (
        (from.row.min(at.row), from.row.max(at.row)),
        (from.step.min(at.step), from.step.max(at.step)),
    )
}
