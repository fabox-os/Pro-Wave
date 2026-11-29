//! A power-of-two ring of samples addressed relative to a moving zero position, as the Undertow
//! engine uses for its input history, its overlap-add output and its window normalisation.
//! Offsets may be negative (the past) or positive (the future); nothing checks for overlap.

pub(crate) struct RingBlock {
    buf: Vec<f32>,
    mask: i32,
    zero: i32,
}

impl RingBlock {
    /// A ring of at least `n` samples (rounded up to a power of two), all zero.
    pub(crate) fn with_size(n: usize) -> Self {
        let size = n.max(1).next_power_of_two();
        RingBlock {
            buf: vec![0.0; size],
            mask: size as i32 - 1,
            zero: 0,
        }
    }

    pub(crate) fn reset(&mut self) {
        self.buf.fill(0.0);
        self.zero = 0;
    }

    #[inline]
    fn at(&self, offset: i32) -> usize {
        (self.zero.wrapping_add(offset) & self.mask) as usize
    }

    pub(crate) fn read(&self, offset: i32) -> f32 {
        self.buf[self.at(offset)]
    }

    pub(crate) fn write_at_zero(&mut self, sample: f32) {
        let i = self.at(0);
        self.buf[i] = sample;
    }

    /// Moves the zero position by `n`.
    pub(crate) fn advance(&mut self, n: i32) {
        self.zero = self.zero.wrapping_add(n) & self.mask;
    }

    pub(crate) fn write_block(&mut self, start: i32, src: &[f32]) {
        for (k, &s) in src.iter().enumerate() {
            let i = self.at(start + k as i32);
            self.buf[i] = s;
        }
    }

    pub(crate) fn read_block(&self, start: i32, dst: &mut [f32]) {
        for (k, d) in dst.iter_mut().enumerate() {
            *d = self.buf[self.at(start + k as i32)];
        }
    }

    /// Adds `src * gain` into the ring from `start`.
    pub(crate) fn add_block(&mut self, start: i32, src: &[f32], gain: f32) {
        for (k, &s) in src.iter().enumerate() {
            let i = self.at(start + k as i32);
            self.buf[i] += s * gain;
        }
    }

    /// Copies `dst.len()` samples out from `start` and zeroes them in the ring.
    pub(crate) fn take_block(&mut self, start: i32, dst: &mut [f32]) {
        for (k, d) in dst.iter_mut().enumerate() {
            let i = self.at(start + k as i32);
            *d = self.buf[i];
            self.buf[i] = 0.0;
        }
    }

    pub(crate) fn clear_block(&mut self, start: i32, n: usize) {
        for k in 0..n {
            let i = self.at(start + k as i32);
            self.buf[i] = 0.0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wraps_and_reads_the_past() {
        let mut r = RingBlock::with_size(5);
        for v in 1..=10 {
            r.write_at_zero(v as f32);
            r.advance(1);
        }
        let mut last = [0.0; 3];
        r.read_block(-3, &mut last);
        assert_eq!(last, [8.0, 9.0, 10.0]);
        r.add_block(-1, &[1.0], 2.0);
        assert_eq!(r.read(-1), 12.0);
        let mut out = [0.0; 2];
        r.take_block(-2, &mut out);
        assert_eq!(out, [9.0, 12.0]);
        assert_eq!(r.read(-1), 0.0);
    }
}
