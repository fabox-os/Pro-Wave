//! Acoustic drum kits with several microphones, the way Logic Pro's Drum Kit Designer offers
//! them. Every sound is synthesized here, offline, from the vibration modes of drum heads and
//! cymbals and from filtered noise: nothing is recorded or copied.
//!
//! A kit has eight [`Piece`]s (kick, snare, hi-hat, three toms, crash, ride), each with one to
//! three articulations, three velocity layers and two round-robin takes of each. Four
//! microphones are mixed while it plays:
//!
//! - **Close:** each piece on its own microphone, with its level and pan.
//! - **Overhead:** a stereo pair above the kit; each piece reaches it after its own distance, from
//!   its own direction, with less low end.
//! - **Room:** the kit's sound in the room (a small feedback delay network reverb).
//! - **Bleed:** each close microphone also hears the other pieces, quieter, darker and later.
//!
//! [`AcousticKit::new`] synthesizes the takes, which takes a moment: call it off the audio
//! thread. Everything else is allocation free.

#![deny(clippy::unwrap_used, clippy::expect_used)]

mod model;
mod player;
mod room;
mod synth;

pub use model::{
    map_key, model_names, KitPreset, KitSettings, MicSettings, Piece, PieceSettings, MODELS, PIECES,
};
pub use player::{AcousticKit, VOICES};

#[cfg(test)]
mod tests;
