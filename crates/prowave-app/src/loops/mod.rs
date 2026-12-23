//! The interface of [`prowave_studio::loops`].
pub(crate) use prowave_studio::loops::*;

mod drag;
#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod follow_tests;
pub(crate) use drag::Dragged;
pub use drag::{drag_source, drop_zone};
pub use factory::ensure as factory_folder;
#[cfg(test)]
pub(crate) use factory::write_all as write_factory_loops;
pub(crate) use place::{add, poll, Target};
