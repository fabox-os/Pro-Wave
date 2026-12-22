//! Linux audio without ALSA in between: JACK and PipeWire clients of our own. Both libraries
//! are loaded at run time, so Pro Wave starts on a system that has neither.
//!
//! [`jack`] is duplex (one callback carries the input and the output, so monitoring has no
//! drift); [`pipewire`] plays only, and recording and monitoring use the usual input there.
//! [`latency`] measures a round trip through JACK (`--loopback` needs `jackd`: PipeWire does
//! not run a client's link to itself).

pub mod latency;

pub(crate) mod jack;
mod jack_api;
pub(crate) mod pipewire;
mod pipewire_api;
mod pipewire_pod;
#[cfg(test)]
mod tests;

use crate::slipstream::Bridge;

/// The most frames handed to a [`Duplex`] at a time; a server's larger period is cut up.
pub(crate) const MAX_FRAMES: usize = 8192;

/// The work of one audio callback.
pub(crate) trait Duplex: Send {
    /// `input` and `output` are interleaved, and cover the same frames. Runs on the audio
    /// thread: no allocation, no lock.
    fn block(&mut self, input: Option<&[f32]>, output: &mut [f32]);
}

impl Duplex for Bridge {
    fn block(&mut self, input: Option<&[f32]>, output: &mut [f32]) {
        Bridge::block(self, input, output);
    }
}
