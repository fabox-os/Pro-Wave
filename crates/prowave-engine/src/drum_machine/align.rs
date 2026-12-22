//! Lines the pads up: a pad whose inserts look ahead comes out late, so the other pads wait
//! for it. The machine then has one latency, which the mixer's delay compensation makes up for
//! (Logic compensates the plug-ins on an instrument's channel strips the same way).

use super::strip::Strip;
use super::PADS;

/// A delay per pad, with room for the longest latency any pad's inserts can have.
pub(super) struct Align {
    /// `room` stereo frames for each pad; empty while no insert looks ahead.
    lines: Vec<[f32; 2]>,
    room: usize,
    /// Where the next frame goes in each pad's line.
    at: usize,
    /// How long each pad's own inserts delay it, and the longest of them.
    own: [usize; PADS],
    latency: usize,
}

impl Default for Align {
    fn default() -> Self {
        Self {
            lines: Vec::new(),
            room: 0,
            at: 0,
            own: [0; PADS],
            latency: 0,
        }
    }
}

impl Align {
    /// Makes room for the latency of `strips`' inserts (off the audio thread: it allocates).
    pub(super) fn make_room(&mut self, strips: &[Strip; PADS], sample_rate: f32) {
        let room = strips
            .iter()
            .map(|s| {
                s.chain.as_ref().map_or(0, |c| {
                    c.fx.iter()
                        .map(|f| f.kind().latency_samples(sample_rate))
                        .sum()
                })
            })
            .max()
            .unwrap_or(0);
        if room != self.room {
            self.room = room;
            self.at = 0;
            self.lines = vec![[0.0; 2]; room * PADS];
        }
        self.measure(strips);
    }

    /// Reads the pads' latencies again (a bypass changed). Allocation free.
    pub(super) fn measure(&mut self, strips: &[Strip; PADS]) {
        for (own, strip) in self.own.iter_mut().zip(strips) {
            *own = strip
                .chain
                .as_ref()
                .map_or(0, |c| c.latency_samples())
                .min(self.room);
        }
        self.latency = self.own.iter().copied().max().unwrap_or(0);
    }

    pub(super) fn latency(&self) -> usize {
        self.latency
    }

    /// Delays pad `pad`'s frame so it comes out with the latest one. Allocation free.
    #[inline]
    pub(super) fn delay(&mut self, pad: usize, l: f32, r: f32) -> (f32, f32) {
        if self.room == 0 {
            return (l, r);
        }
        let wait = self.latency - self.own[pad];
        let line = &mut self.lines[pad * self.room..(pad + 1) * self.room];
        // The frame written `wait` frames ago (this frame's place still holds the one from
        // `room` frames ago).
        let out = if wait == 0 {
            [l, r]
        } else {
            line[(self.at + self.room - wait) % self.room]
        };
        line[self.at] = [l, r];
        (out[0], out[1])
    }

    /// Moves to the next frame, once all the pads have been delayed.
    #[inline]
    pub(super) fn advance(&mut self) {
        if self.room > 0 {
            self.at = (self.at + 1) % self.room;
        }
    }
}
