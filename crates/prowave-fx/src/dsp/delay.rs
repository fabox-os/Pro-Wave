/// A delay line with linear interpolation. The buffer is a power of two long.
#[derive(Clone, Debug)]
pub struct Line {
    buf: Vec<f32>,
    pos: usize,
    mask: usize,
    /// The longest delay [`Line::read`] and [`Line::read_cubic`] take, worked out once.
    longest: f32,
    longest_cubic: f32,
}

impl Default for Line {
    fn default() -> Self {
        Line::new(1)
    }
}

impl Line {
    pub fn new(max_samples: usize) -> Self {
        let len = (max_samples + 2).next_power_of_two().max(4);
        Self {
            buf: vec![0.0; len],
            pos: 0,
            mask: len - 1,
            longest: (len - 2) as f32,
            longest_cubic: (len - 4) as f32,
        }
    }

    #[inline]
    pub fn push(&mut self, x: f32) {
        self.pos = (self.pos + 1) & self.mask;
        self.buf[self.pos] = x;
    }

    /// The sample written `delay` samples ago (a fraction is interpolated).
    #[inline]
    pub fn read(&self, delay: f32) -> f32 {
        let d = delay.clamp(1.0, self.longest);
        // Through `i32`: a float becomes a `usize` in several more instructions.
        let whole = d as i32 as usize;
        let frac = d - whole as f32;
        let a = self.buf[self.pos.wrapping_sub(whole) & self.mask];
        let b = self.buf[self.pos.wrapping_sub(whole + 1) & self.mask];
        a + (b - a) * frac
    }

    /// [`Line::read`] with four-point interpolation, which keeps the highs of a delay that
    /// moves or sits between two samples.
    #[inline]
    pub fn read_cubic(&self, delay: f32) -> f32 {
        let d = delay.clamp(2.0, self.longest_cubic);
        let whole = d as i32 as usize;
        let t = d - whole as f32;
        let at = |k: usize| self.buf[self.pos.wrapping_sub(k) & self.mask];
        let (a, b, c, e) = (at(whole - 1), at(whole), at(whole + 1), at(whole + 2));
        let c1 = 0.5 * (c - a);
        let c2 = a - 2.5 * b + 2.0 * c - 0.5 * e;
        let c3 = 0.5 * (e - a) + 1.5 * (b - c);
        ((c3 * t + c2) * t + c1) * t + b
    }

    /// Silences the line.
    pub fn clear(&mut self) {
        self.buf.fill(0.0);
    }

    /// The longest delay the line can give, in samples.
    pub fn longest(&self) -> usize {
        self.mask - 1
    }
}
