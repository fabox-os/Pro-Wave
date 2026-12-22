//! The room microphones' sound: a pre-delay into four delay lines that feed each other (a
//! feedback delay network with a Hadamard matrix), damped as in a real room. Allocates only in
//! [`Room::new`].

/// The delays of the four lines at full size, in seconds (mutually prime at 48 kHz).
const LINES: [f32; 4] = [0.0311, 0.0373, 0.0421, 0.0479];
const PRE_DELAY: f32 = 0.014;

struct Line {
    buf: Vec<f32>,
    at: usize,
    len: usize,
    low: f32,
}

impl Line {
    fn new(frames: usize) -> Self {
        Self {
            buf: vec![0.0; frames.max(1)],
            at: 0,
            len: frames.max(1),
            low: 0.0,
        }
    }

    fn read(&self) -> f32 {
        let n = self.buf.len();
        self.buf[(self.at + n - self.len.min(n)) % n]
    }

    fn write(&mut self, x: f32) {
        self.buf[self.at] = x;
        self.at = (self.at + 1) % self.buf.len();
    }
}

pub(crate) struct Room {
    sr: f32,
    pre: Line,
    lines: [Line; 4],
    gains: [f32; 4],
}

impl Room {
    pub(crate) fn new(sr: f32) -> Self {
        let mut pre = Line::new((PRE_DELAY * sr) as usize + 1);
        pre.len = pre.buf.len() - 1;
        let mut room = Self {
            sr,
            pre,
            lines: LINES.map(|s| Line::new((s * sr) as usize + 1)),
            gains: [0.0; 4],
        };
        room.set_size(0.4);
        room
    }

    /// Size 0 to 1: longer lines and a longer ring (0.25 to 1.8 seconds).
    pub(crate) fn set_size(&mut self, size: f32) {
        let size = size.clamp(0.0, 1.0);
        let t60 = 0.25 + 1.55 * size;
        for ((line, gain), seconds) in self.lines.iter_mut().zip(&mut self.gains).zip(LINES) {
            let s = seconds * (0.4 + 0.6 * size);
            line.len = ((s * self.sr) as usize).clamp(1, line.buf.len() - 1);
            *gain = 10f32.powf(-3.0 * s / t60);
        }
    }

    pub(crate) fn process(&mut self, x: f32) -> (f32, f32) {
        self.pre.write(x);
        let x = self.pre.read();
        let mut y = [0.0f32; 4];
        for (v, line) in y.iter_mut().zip(&mut self.lines) {
            // The air and walls take the top end first.
            let out = line.read();
            line.low += (out - line.low) * 0.45;
            *v = line.low;
        }
        let [a, b, c, d] = y;
        let mixed = [a + b + c + d, a - b + c - d, a + b - c - d, a - b - c + d];
        for ((line, m), g) in self.lines.iter_mut().zip(mixed).zip(self.gains) {
            let v = x + 0.5 * m * g;
            line.write(if v.is_finite() { v } else { 0.0 });
        }
        ((a + c) * 0.5, (b + d) * 0.5)
    }
}
