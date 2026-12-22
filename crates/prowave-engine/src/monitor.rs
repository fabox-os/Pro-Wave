//! Input monitoring: hearing an audio track's input through its channel strip (Logic: the I
//! button). The input device and the output device run on separate clocks and may run at
//! different rates, so the input is resampled here, and a backlog is dropped rather than heard
//! as a growing delay. Runs on the audio thread: no allocation, no lock.
use rtrb::Consumer;

/// Tracks that can monitor at the same time.
pub const MAX_MONITORS: usize = 8;
/// Channels of the input that can be monitored.
const CHANNELS: usize = 32;
/// More input than this waiting (seconds) is dropped...
const MAX_BACKLOG: f32 = 0.03;
/// ...down to this much.
const TARGET_BACKLOG: f32 = 0.01;

/// One track hearing its input. `channel` counts from 0; `stereo` takes the next one too.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MonitorTrack {
    pub track: u16,
    pub channel: u16,
    pub stereo: bool,
}

/// The live input as the audio thread receives it, interleaved.
pub struct InputFeed {
    ring: Consumer<f32>,
    /// Whether nothing was heard from it yet: what waits then is old.
    fresh: bool,
    /// Set when the input runs on the output's clock: the blocks of input that may wait.
    spare_blocks: Option<usize>,
    /// For how many output frames more than the block about to be heard has been waiting.
    behind: usize,
    channels: usize,
    rate: f32,
    step: f64,
    pos: f64,
    a: [f32; CHANNELS],
    b: [f32; CHANNELS],
}

impl InputFeed {
    /// `ring` delivers `channels` interleaved channels at `rate` frames per second.
    pub fn new(ring: Consumer<f32>, channels: usize, rate: u32) -> Self {
        Self {
            ring,
            fresh: true,
            spare_blocks: None,
            behind: 0,
            channels: channels.max(1),
            rate: rate.max(1) as f32,
            step: 1.0,
            pos: 0.0,
            a: [0.0; CHANNELS],
            b: [0.0; CHANNELS],
        }
    }

    /// Frames waiting in the ring, for tests.
    #[cfg(test)]
    pub(crate) fn waiting_frames(&self) -> usize {
        self.ring.slots() / self.channels
    }

    /// Says that every callback brings the input of the block it renders (one duplex callback,
    /// as JACK's): nothing more is ever kept waiting.
    #[cfg(target_os = "linux")]
    pub(crate) fn lock_step(&mut self) {
        self.spare_blocks = Some(0);
    }

    /// Says that the input runs in the same server graph as the output (PipeWire), a block a
    /// cycle each, in either order: one block more than the next may wait, never more.
    pub fn same_graph(&mut self) {
        self.spare_blocks = Some(1);
    }

    /// Sets the output's sample rate.
    pub(crate) fn set_output_rate(&mut self, rate: f32) {
        self.step = f64::from(self.rate) / f64::from(rate.max(1.0));
    }

    /// Once per block of `frames` output frames: drops what nobody is hearing, or the part that
    /// would only add delay. What this block is about to use is never a backlog, however long
    /// the server's period is.
    pub(crate) fn trim(&mut self, listening: bool, frames: usize) {
        let waiting = self.ring.slots() / self.channels;
        let block = (frames as f64 * self.step).ceil() as usize;
        let fresh = std::mem::take(&mut self.fresh);
        let excess = if !listening {
            waiting
        } else if fresh {
            waiting.saturating_sub(block)
        } else if let Some(spare) = self.spare_blocks {
            // A spare block that is there for a whole second is not jitter: it is delay.
            self.behind = if waiting > block {
                self.behind + frames
            } else {
                0
            };
            if waiting > block * (1 + spare) || self.behind as f32 >= self.rate {
                self.behind = 0;
                waiting.saturating_sub(block)
            } else {
                0
            }
        } else if waiting > block + (self.rate * MAX_BACKLOG) as usize {
            waiting - block - (self.rate * TARGET_BACKLOG) as usize
        } else {
            0
        };
        if let Ok(chunk) = self.ring.read_chunk(excess * self.channels) {
            chunk.commit_all();
        }
    }

    /// Moves on by one output frame.
    pub(crate) fn advance(&mut self) {
        self.pos += self.step;
        while self.pos >= 1.0 {
            self.pos -= 1.0;
            self.a = self.b;
            if self.ring.slots() >= self.channels {
                for c in 0..self.channels {
                    let s = self.ring.pop().unwrap_or(0.0);
                    if c < CHANNELS {
                        self.b[c] = s;
                    }
                }
            } else {
                // The input fell behind: silence, not a stuck sample.
                self.b = [0.0; CHANNELS];
            }
        }
    }

    /// `channel` at this output frame.
    pub(crate) fn value(&self, channel: usize) -> f32 {
        let c = channel.min(CHANNELS - 1);
        let v = self.a[c] + (self.b[c] - self.a[c]) * self.pos as f32;
        if v.is_finite() {
            v
        } else {
            0.0
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use rtrb::RingBuffer;

    #[test]
    fn the_same_rate_passes_the_samples_through() {
        let (mut tx, rx) = RingBuffer::new(64);
        let mut feed = InputFeed::new(rx, 2, 48_000);
        feed.set_output_rate(48_000.0);
        for s in [0.1, 0.2, 0.3, 0.4] {
            tx.push(s).unwrap();
        }
        feed.advance();
        feed.advance();
        assert_eq!((feed.value(0), feed.value(1)), (0.1, 0.2));
        feed.advance();
        assert_eq!((feed.value(0), feed.value(1)), (0.3, 0.4));
    }

    #[test]
    fn a_slower_input_is_interpolated() {
        let (mut tx, rx) = RingBuffer::new(64);
        let mut feed = InputFeed::new(rx, 1, 24_000);
        feed.set_output_rate(48_000.0);
        for s in [0.0, 1.0, 1.0] {
            tx.push(s).unwrap();
        }
        for _ in 0..5 {
            feed.advance();
        }
        assert!((feed.value(0) - 0.5).abs() < 1e-6, "{}", feed.value(0));
    }

    #[test]
    fn running_out_of_input_goes_silent() {
        let (mut tx, rx) = RingBuffer::new(64);
        let mut feed = InputFeed::new(rx, 1, 48_000);
        feed.set_output_rate(48_000.0);
        tx.push(0.9).unwrap();
        for _ in 0..4 {
            feed.advance();
        }
        assert_eq!(feed.value(0), 0.0);
    }

    #[test]
    fn a_backlog_never_becomes_a_delay() {
        let (mut tx, rx) = RingBuffer::new(48_000);
        let mut feed = InputFeed::new(rx, 1, 48_000);
        feed.trim(true, 0);
        for _ in 0..4_800 {
            tx.push(0.1).unwrap();
        }
        feed.trim(true, 0);
        assert_eq!(feed.ring.slots(), 480, "100 ms is cut to 10 ms");
        feed.trim(false, 0);
        assert_eq!(feed.ring.slots(), 0, "nobody listens");
    }

    #[test]
    fn what_piled_up_before_the_feed_was_first_heard_is_dropped() {
        let (mut tx, rx) = RingBuffer::new(8_192);
        let mut feed = InputFeed::new(rx, 1, 48_000);
        feed.set_output_rate(48_000.0);
        // 20 ms came in before the engine took the feed: not heard late, not kept.
        for _ in 0..960 {
            tx.push(0.1).unwrap();
        }
        feed.trim(true, 64);
        assert_eq!(feed.waiting_frames(), 64);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_duplex_input_never_waits_longer_than_its_block() {
        let (mut tx, rx) = RingBuffer::new(8_192);
        let mut feed = InputFeed::new(rx, 1, 48_000);
        feed.set_output_rate(48_000.0);
        feed.lock_step();
        for block in 0..4 {
            // A late cycle leaves a block behind in the ring.
            for _ in 0..if block == 2 { 128 } else { 64 } {
                tx.push(0.1).unwrap();
            }
            feed.trim(true, 64);
            assert_eq!(feed.waiting_frames(), 64, "block {block}");
            for _ in 0..64 {
                feed.advance();
            }
        }
    }

    #[test]
    fn in_one_graph_a_block_of_order_jitter_is_kept_and_no_more() {
        let (mut tx, rx) = RingBuffer::new(8_192);
        let mut feed = InputFeed::new(rx, 1, 48_000);
        feed.set_output_rate(48_000.0);
        feed.same_graph();
        feed.trim(true, 256);
        for (arrived, left) in [(512, 512), (0, 256), (512, 512), (512, 256)] {
            for _ in 0..arrived {
                tx.push(0.1).unwrap();
            }
            feed.trim(true, 256);
            assert_eq!(feed.waiting_frames(), left, "after {arrived} frames");
            for _ in 0..256 {
                feed.advance();
            }
        }
        // A spare block that stays for a second is dropped.
        for _ in 0..256 {
            tx.push(0.1).unwrap();
        }
        let mut left = Vec::new();
        for _ in 0..200 {
            for _ in 0..256 {
                tx.push(0.1).unwrap();
            }
            feed.trim(true, 256);
            left.push(feed.waiting_frames());
            for _ in 0..256 {
                feed.advance();
            }
        }
        assert_eq!((left[0], left[199]), (512, 256));
    }

    #[test]
    fn the_block_about_to_be_heard_is_not_a_backlog() {
        let (mut tx, rx) = RingBuffer::new(8_192);
        let mut feed = InputFeed::new(rx, 1, 48_000);
        feed.set_output_rate(48_000.0);
        // A server period of 2048 frames (43 ms) has just delivered its input.
        for _ in 0..2_048 {
            tx.push(0.1).unwrap();
        }
        feed.trim(true, 2_048);
        assert_eq!(feed.waiting_frames(), 2_048, "all of it is heard");
    }

    #[test]
    fn more_channels_than_it_keeps_are_skipped_in_step() {
        let (mut tx, rx) = RingBuffer::new(256);
        let mut feed = InputFeed::new(rx, CHANNELS + 2, 48_000);
        feed.set_output_rate(48_000.0);
        for frame in 0..2 {
            for c in 0..CHANNELS + 2 {
                tx.push((frame * 100 + c) as f32).unwrap();
            }
        }
        feed.advance();
        feed.advance();
        feed.advance();
        assert_eq!(feed.value(1), 101.0);
    }
}
