//! A delay line read at fractions of a sample, and the chorus built on it.

pub struct Delay {
    buf: Vec<f32>,
    write: usize,
}

impl Delay {
    /// Holds up to `len` samples. Allocates.
    pub fn new(len: usize) -> Self {
        Self {
            buf: vec![0.0; len.max(4).next_power_of_two()],
            write: 0,
        }
    }

    pub fn push(&mut self, x: f32) {
        self.write = (self.write + 1) & (self.buf.len() - 1);
        self.buf[self.write] = x;
    }

    /// The sample `delay` samples before the last one pushed.
    pub fn read(&self, delay: f32) -> f32 {
        let d = delay.clamp(0.0, (self.buf.len() - 2) as f32);
        let whole = d as usize;
        let frac = d - whole as f32;
        let mask = self.buf.len() - 1;
        let a = self.buf[(self.write + self.buf.len() - whole) & mask];
        let b = self.buf[(self.write + self.buf.len() - whole - 1) & mask];
        a + (b - a) * frac
    }

    pub fn clear(&mut self) {
        self.buf.fill(0.0);
    }
}

/// A stereo chorus: two modulated delays.
pub struct Chorus {
    line: Delay,
    phase: f32,
    sr: f32,
}

impl Chorus {
    pub fn new(sr: f32) -> Self {
        Self {
            line: Delay::new((sr * 0.03) as usize),
            phase: 0.0,
            sr,
        }
    }

    pub fn tick(&mut self, x: f32, mix: f32) -> (f32, f32) {
        self.line.push(x);
        if mix <= 0.0 {
            return (x, x);
        }
        self.phase = crate::dsp::wrap(self.phase + 0.8 / self.sr);
        let at = |p: f32| (0.008 + 0.004 * crate::dsp::sine(p)) * self.sr;
        let l = self.line.read(at(self.phase));
        let r = self.line.read(at(self.phase + 0.33));
        (x + (l - x) * mix * 0.5, x + (r - x) * mix * 0.5)
    }
}
