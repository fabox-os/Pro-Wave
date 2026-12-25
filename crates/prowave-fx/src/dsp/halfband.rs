/// One side of the 31-tap half-band filter that doubles the sample rate around a
/// non-linearity (Kaiser window, 8 stops at the base rate, about 45 dB down from 6 kHz). The
/// taps are symmetric, so only one side is stored; the centre is the flat half.
const HB_SIDE: [f32; 8] = [
    0.313_045_53,
    -0.091_224_81,
    0.041_536_7,
    -0.019_227_64,
    0.008_020_324,
    -0.002_734_441,
    0.000_642_254,
    -0.000_049_63,
];
const HB_CENTRE: f32 = 0.499_983_4;

/// The delay the up and down pair adds, in samples at the base rate: measured as 14.5 samples,
/// reported rounded up, to keep a mix from running ahead of the processed sound.
pub const HALFBAND_PAIR_LATENCY: usize = 15;

/// A 31-tap half-band filter, one run per channel: doubles or halves the rate.
#[derive(Clone, Copy, Debug, Default)]
pub struct Halfband {
    buf: [f32; 32],
    /// Where the newest sample went.
    pos: usize,
}

impl Halfband {
    /// One sample in, one sample out.
    #[inline]
    pub fn tick(&mut self, x: f32) -> f32 {
        self.pos = (self.pos + 1) & 31;
        self.buf[self.pos] = x;
        let at = |d: usize| self.buf[(self.pos + 32 - d) & 31];
        // The centre tap is the middle of the window, fifteen samples back.
        let mut y = HB_CENTRE * at(15);
        for (i, w) in HB_SIDE.iter().enumerate() {
            let k = 2 * i + 1;
            y += w * (at(15 - k) + at(15 + k));
        }
        y
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// Runs `f` at twice the sample rate around one input sample.
    #[inline]
    pub fn oversample(
        up: &mut Halfband,
        down: &mut Halfband,
        x: f32,
        mut f: impl FnMut(f32) -> f32,
    ) -> f32 {
        let u0 = up.tick(x) * 2.0;
        let u1 = up.tick(0.0) * 2.0;
        let y0 = f(u0);
        let y1 = f(u1);
        let _ = down.tick(y0);
        down.tick(y1)
    }
}
