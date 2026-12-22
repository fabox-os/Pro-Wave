//! Loops: matching an Apple Loop to the project's tempo and key, dragging it from the browser
//! onto the Tracks area, and the loops Pro Wave comes with.
pub(crate) mod adapt;
mod drag;
mod factory;
mod place;

pub(crate) use drag::Dragged;
pub use drag::{drag_source, drop_zone};
pub use factory::ensure as factory_folder;
pub(crate) use place::loops_dir;
pub use place::{add, poll, Job, Target};
