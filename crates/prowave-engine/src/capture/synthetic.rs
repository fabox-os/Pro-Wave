//! A capture with no audio device, fed by the program itself: the same ring, meters, writer
//! thread and files as a device's, for tests of what records from the input.

use std::sync::Arc;

use rtrb::{Producer, RingBuffer};

use super::{push, Capture, Shared, MAX_INPUT_CHANNELS, RING_SECONDS};

/// Plays the part of a device's callback for a [`Capture`] made by [`Capture::synthetic`].
pub struct SyntheticInput {
    producer: Producer<f32>,
    shared: Arc<Shared>,
    channels: usize,
}

impl SyntheticInput {
    /// Delivers interleaved samples (whole frames), as one callback of the device would.
    pub fn push(&mut self, samples: &[f32]) {
        push(samples, self.channels, &mut self.producer, &self.shared);
    }
}

impl Capture {
    /// A capture of `channels` channels at `sample_rate` Hz that hears what the returned
    /// [`SyntheticInput`] is given. Its ring holds as many seconds as a device's.
    pub fn synthetic(channels: u16, sample_rate: u32) -> (Capture, SyntheticInput) {
        let channels = channels.clamp(1, MAX_INPUT_CHANNELS as u16);
        let sample_rate = sample_rate.clamp(8_000, 384_000);
        let (producer, consumer) =
            RingBuffer::new(sample_rate as usize * usize::from(channels) * RING_SECONDS);
        let shared = Arc::new(Shared::new());
        let capture = Capture::with_ring(consumer, shared.clone(), channels, sample_rate);
        let input = SyntheticInput {
            producer,
            shared,
            channels: usize::from(channels),
        };
        (capture, input)
    }
}
