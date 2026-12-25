//! Loops: matching an Apple Loop to the project's tempo and key, keeping it matched when they
//! change, previewing and dragging it from the browser, and the loops Pro Wave comes with.

#[cfg(any(test, feature = "test-support"))]
pub use factory::write_all as write_factory_loops;
pub use place::loops_dir;
pub use place::{Job, Target};
pub use prowave_document::loops::{adapt, link};
pub mod factory;

pub mod follow;

pub mod notes;

pub mod preview;
pub use factory::ensure as factory_folder;
pub use follow::FollowState;

/// Whether region `r` is an audio loop that follows the project.
pub fn follows(r: &crate::model::Region) -> bool {
    r.audio
        .as_ref()
        .is_some_and(|a| a.follow.is_some() && a.flex.is_none())
}

/// `p` as it sounds now: each following loop is the copy made for it, no longer linked to its
/// original. For a player that cannot make the copies itself.
#[cfg(any(test, feature = "test-support", target_arch = "wasm32"))]
pub fn as_played(p: &crate::model::Project) -> std::borrow::Cow<'_, crate::model::Project> {
    let linked = |r: &crate::model::Region| r.audio.as_ref().is_some_and(|a| a.follow.is_some());
    if !p.tracks.iter().any(|t| t.regions.iter().any(linked)) {
        return std::borrow::Cow::Borrowed(p);
    }
    let mut copy = p.clone();
    for region in copy.tracks.iter_mut().flat_map(|t| &mut t.regions) {
        if let Some(audio) = region.audio.as_mut() {
            audio.follow = None;
        }
    }
    std::borrow::Cow::Owned(copy)
}

pub mod place;

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod follow_tests;
