//! What Pro Wave needs to run in a browser, apart from the app itself (which is the same egui
//! code as on the desktop): stand-ins for the desktop-only libraries, and on `wasm32` the
//! bindings for the Origin Private File System and the AudioWorklet.
//!
//! The web build is `cargo xtask web`; see `docs/WEB.md`.
mod dialogs;
pub mod dl;
#[cfg(target_arch = "wasm32")]
pub mod host;

pub use dialogs::{take_asked as take_dialog_asked, FileDialog};
