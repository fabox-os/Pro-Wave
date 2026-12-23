//! The browser build (docs/WEB.md): the same egui interface drawn in a canvas, the engine in
//! an AudioWorklet and projects in the browser's own storage (OPFS).
//!
//! The program is one wasm module, loaded twice: by the page, which runs the interface
//! (`page`), and by the audio worklet, which runs [`player::Player`] (`worklet`). They talk
//! with the messages of [`link`].
//!
//! The parts that need no browser are also built for the desktop's tests.

pub(crate) mod link;
pub(crate) mod player;
pub(crate) mod storage;

#[cfg(target_arch = "wasm32")]
mod page;
#[cfg(target_arch = "wasm32")]
mod worklet;
#[cfg(target_arch = "wasm32")]
pub(crate) use page::{
    ask_name, ask_open, audition, deliver, download, fill_meters, frame, open, pick, save_to, start,
};
