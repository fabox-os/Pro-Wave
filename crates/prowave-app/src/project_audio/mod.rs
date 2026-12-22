//! Project Audio: the recordings of the project, their regions, and what can be done with the
//! files. Nothing here ever changes or deletes a recording on disk.
pub(crate) mod ops;
mod pool;
mod window;

pub use pool::*;
pub(crate) use window::{Request, View, FEATURE};
