//! Project Audio: the recordings of the project, their regions, and what can be done with the
//! files. Nothing here ever changes or deletes a recording on disk.
pub use prowave_document::project_audio::*;
pub use window::{Request, View, FEATURE};

pub mod window;

pub mod ops;

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests;
