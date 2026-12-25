//! The threads, temporary folder and process id of the program, asked for in one place.

pub use std::thread::{spawn, Builder};

/// The folder for temporary files.
pub fn temp_dir() -> std::path::PathBuf {
    std::env::temp_dir()
}

/// The id of this process.
pub fn process_id() -> u32 {
    std::process::id()
}
