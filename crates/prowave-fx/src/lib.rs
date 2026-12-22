//! Pro Wave's audio effects, apart from the engine that plays them.
//!
//! An effect is made off the audio thread ([`Kind::make`]), with every buffer it will need;
//! [`Processor::set`], [`Processor::set_bank`] and [`Processor::process`] then run on the audio
//! thread without allocating. Parameters are numbers in natural units described by
//! [`Kind::params`]; effects with more settings than that (the taps of a delay, the pedals of a
//! pedalboard, an EQ curve) keep them in a *bank*, a flat list of numbers.
pub mod dsp;
mod kind;
mod param;

pub mod amp;
pub mod autofilter;
pub mod channel_eq;
pub mod chromaverb;
pub mod compressor;
pub mod delay_designer;
pub mod distortion;
pub mod echo;
pub mod exciter;
pub mod match_eq;
pub mod modulation;
pub mod pedalboard;
pub mod ringshifter;
pub mod subbass;
pub mod voice;

pub use kind::Kind;
pub use param::{p, pl, ParamInfo};

use std::fmt::Debug;

/// Note lengths offered by the tempo-synced effects, shortest first.
pub const NOTE_NAMES: [&str; 13] = [
    "1/32", "1/16T", "1/16", "1/16.", "1/8T", "1/8", "1/8.", "1/4T", "1/4", "1/4.", "1/2", "1/2.",
    "1/1",
];
/// The length of each entry of [`NOTE_NAMES`] in quarter notes.
pub const NOTE_BEATS: [f32; 13] = [
    0.125,
    1.0 / 6.0,
    0.25,
    0.375,
    1.0 / 3.0,
    0.5,
    0.75,
    2.0 / 3.0,
    1.0,
    1.5,
    2.0,
    3.0,
    4.0,
];

/// Seconds of note `index` of [`NOTE_NAMES`] at `bpm`.
pub fn note_seconds(index: f32, bpm: f32) -> f32 {
    let i = (index.round().max(0.0) as usize).min(NOTE_BEATS.len() - 1);
    NOTE_BEATS[i] * 60.0 / bpm.clamp(20.0, 999.0)
}

/// One stereo effect with its state.
pub trait Processor: Debug + Send {
    /// New parameter values, already in range. No allocation.
    fn set(&mut self, params: &[f32]);

    /// New settings bank. No allocation; a short or damaged bank is read as far as it goes.
    fn set_bank(&mut self, _bank: &[f32]) {}

    /// The project tempo, for effects that follow it.
    fn set_tempo(&mut self, _bpm: f32) {}

    /// One stereo frame in, one out. `key` is the side chain, when the effect has one set.
    fn process(&mut self, l: f32, r: f32, key: Option<(f32, f32)>) -> (f32, f32);

    /// Clears tails and filter memory.
    fn reset(&mut self);

    /// Gain reduction now, in dB, for the meter of a dynamics effect.
    fn reduction_db(&self) -> f32 {
        0.0
    }

    /// A copy with the same state.
    fn clone_box(&self) -> Box<dyn Processor>;
}

impl Clone for Box<dyn Processor> {
    fn clone(&self) -> Self {
        self.clone_box()
    }
}

#[cfg(test)]
mod testing;
