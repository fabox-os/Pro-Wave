//! Dolby Atmos in a project (Logic Pro: Project Settings > Spatial Audio, the Surround Panner
//! and the 3D Object Panner). A track that is not placed keeps its pan knob and plays into L
//! and R of the 7.1.2 bed; a placed one is in the bed where the surround panner puts it, or
//! is a 3D object of its own. See `prowave_engine::spatial` for the room.

mod panner;
pub(crate) mod window;

pub(crate) use panner::knob;
pub(crate) use prowave_document::atmos::*;
pub(crate) use window::{State, FEATURE};
