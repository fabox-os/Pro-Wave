//! The peak level of each pad's strip, after its fader, for the mixer's meters. The machine
//! gathers the peaks and publishes them every few milliseconds into atomics; the reader takes
//! them without any lock.

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

use super::PADS;

/// Frames between two publications.
const EVERY: u32 = 256;

/// The peaks the UI reads, left and right for each pad.
pub struct PadMeters {
    /// `f32` bits; for numbers that are not negative the order of the bits is that of the values.
    peaks: [[AtomicU32; 2]; PADS],
}

impl Default for PadMeters {
    fn default() -> Self {
        Self {
            peaks: std::array::from_fn(|_| std::array::from_fn(|_| AtomicU32::new(0))),
        }
    }
}

impl PadMeters {
    /// The loudest sample of `pad` since the last call, `(left, right)`.
    pub fn take(&self, pad: usize) -> (f32, f32) {
        let Some([l, r]) = self.peaks.get(pad) else {
            return (0.0, 0.0);
        };
        (
            f32::from_bits(l.swap(0, Ordering::Relaxed)),
            f32::from_bits(r.swap(0, Ordering::Relaxed)),
        )
    }
}

/// The machine's side: what it heard since it last published.
pub(super) struct Levels {
    out: Option<Arc<PadMeters>>,
    held: [[f32; 2]; PADS],
    frames: u32,
}

impl Default for Levels {
    fn default() -> Self {
        Self {
            out: None,
            held: [[0.0; 2]; PADS],
            frames: 0,
        }
    }
}

impl Levels {
    pub(super) fn send_to(&mut self, out: Arc<PadMeters>) {
        self.out = Some(out);
    }

    /// One frame of `pad` (finite values).
    #[inline]
    pub(super) fn hear(&mut self, pad: usize, l: f32, r: f32) {
        let h = &mut self.held[pad];
        h[0] = h[0].max(l.abs());
        h[1] = h[1].max(r.abs());
    }

    /// A frame has passed.
    #[inline]
    pub(super) fn advance(&mut self) {
        self.frames += 1;
        if self.frames < EVERY {
            return;
        }
        self.frames = 0;
        let Some(out) = &self.out else { return };
        for (held, cells) in self.held.iter_mut().zip(&out.peaks) {
            for (v, cell) in held.iter_mut().zip(cells) {
                if *v > 0.0 {
                    cell.fetch_max(v.to_bits(), Ordering::Relaxed);
                    *v = 0.0;
                }
            }
        }
    }
}
