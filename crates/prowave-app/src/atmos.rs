//! Dolby Atmos in a project (Logic Pro: Project Settings > Spatial Audio, the Surround Panner
//! and the 3D Object Panner). A track that is not placed keeps its pan knob and plays into L
//! and R of the 7.1.2 bed; a placed one is in the bed where the surround panner puts it, or
//! is a 3D object of its own. See `prowave_engine::spatial` for the room.

mod file;
mod lanes;
mod panner;
mod sync;
mod window;

pub(crate) use file::{apply_doc, to_doc};
pub(crate) use lanes::{axis_label, axis_text, lane_choices, set_axis, write_position};
pub(crate) use panner::knob;
pub(crate) use sync::{objects, setup, ObjectSource};
pub(crate) use window::{State, FEATURE};

use prowave_engine::spatial::Monitor;

/// The project's Atmos settings (each track's place is in its parameters).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Atmos {
    /// The strips are mixed in the room, and File > Export offers an ADM BWF.
    pub on: bool,
    pub monitor: Monitor,
}
