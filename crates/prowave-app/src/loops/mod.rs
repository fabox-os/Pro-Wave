//! Loops: matching an Apple Loop to the project's tempo and key, keeping it matched when they
//! change, previewing and dragging it from the browser, and the loops Pro Wave comes with.
pub(crate) mod adapt;
pub(crate) mod doc;
mod drag;
mod factory;
mod follow;
#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod follow_tests;
pub(crate) mod link;
mod notes;
mod place;
pub(crate) mod preview;

pub(crate) use adapt::LoopKey;
pub(crate) use drag::Dragged;
pub use drag::{drag_source, drop_zone};
pub use factory::ensure as factory_folder;
#[cfg(test)]
pub(crate) use factory::write_all as write_factory_loops;
pub(crate) use follow::{shift_notes, FollowState};
pub(crate) use place::loops_dir;
pub use place::{add, poll, Job, Target};

/// Whether region `r` is an audio loop that follows the project.
pub(crate) fn follows(r: &crate::model::Region) -> bool {
    r.audio
        .as_ref()
        .is_some_and(|a| a.follow.is_some() && a.flex.is_none())
}
