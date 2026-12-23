//! The mapping view of the Smart Controls: what the chosen knob moves, over which part of its
//! range, its name, and Learn (the next control moved anywhere is added to the knob).

use crate::smart_targets::Scope;
pub use crate::smart_targets::Target;

/// Learn is listening: for which knob, and where every control stood when it started.
pub struct Learn {
    pub scope: Scope,
    pub knob: usize,
    pub before: Vec<(Target, f32)>,
}
