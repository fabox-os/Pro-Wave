//! The real-time side of Live Loops (Logic Pro equivalent): a [`Launcher`] that plays the loops
//! of a grid, one at a time on each row (track), starting and stopping them on the musical grid,
//! and the [`RemixProcessor`] that plays with the whole mix (Gate, Filter, Repeater, Reverse).
//!
//! Positions are in beats (quarter notes) of the song. Everything here runs on the audio
//! thread: nothing allocates, frees or locks. A clip that is no longer needed is handed back
//! through [`Launcher::take_retired`] to be freed elsewhere.
#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used)]

mod launcher;
mod remix;

pub use launcher::{Clip, Command, Content, Event, Launcher, Note};
pub use remix::{Pad, Remix, RemixProcessor, GATE_RATES, REPEAT_LENGTHS, REVERSE_LENGTHS};
