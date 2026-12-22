//! Loops: matching an Apple Loop to the project's tempo and key, dragging it from the browser
//! onto the Tracks area, and the loops Pro Wave comes with.
mod adapt;
mod drag;
mod factory;
mod place;

pub use drag::{drag_source, drop_zone};
pub use factory::ensure as factory_folder;
pub use place::{add, poll, Job, Target};
