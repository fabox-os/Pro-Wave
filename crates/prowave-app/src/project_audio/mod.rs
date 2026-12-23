//! Project Audio: the recordings of the project, their regions, and what can be done with the
//! files. Nothing here ever changes or deletes a recording on disk.
pub(crate) mod ops;
pub(crate) mod window;

pub use prowave_document::project_audio::*;
pub(crate) use window::{Request, View, FEATURE};
