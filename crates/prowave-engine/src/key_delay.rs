//! Delay compensation of a side chain: the signal of the key bus waits for the effect that
//! listens to it, when the effect hears its own strip later than the bus fills.

use prowave_fx::dsp::Line;

/// The longest a key waits (170 ms at 48 kHz), so that the lines can be made with the effect.
const CAPACITY: u32 = 8_192;

/// The delay of one effect's side chain. Made with the effect, off the audio thread; the
/// effects with no side chain have none.
#[derive(Clone, Debug, Default)]
pub(crate) struct KeyDelay {
    lines: Option<Box<[Line; 2]>>,
    samples: u32,
}

impl KeyDelay {
    pub(crate) fn new(has_side_chain: bool) -> Self {
        let lines = || Box::new([(); 2].map(|_| Line::new(CAPACITY as usize)));
        Self {
            lines: has_side_chain.then(lines),
            samples: 0,
        }
    }

    pub(crate) fn set(&mut self, samples: u32) {
        self.samples = samples.min(CAPACITY);
    }

    /// One frame of the key, as late as it has to be.
    #[inline]
    pub(crate) fn through(&mut self, (l, r): (f32, f32)) -> (f32, f32) {
        let Some(lines) = self.lines.as_mut() else {
            return (l, r);
        };
        lines[0].push(l);
        lines[1].push(r);
        if self.samples == 0 {
            return (l, r);
        }
        let at = self.samples as f32;
        (lines[0].read(at), lines[1].read(at))
    }
}
