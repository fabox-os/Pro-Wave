//! The Remix FX: what the X/Y pads do to the whole mix while they are held. Gate chops it in
//! time, Filter sweeps a low-pass (left) or high-pass (right), Repeater loops the last slice
//! and Reverse plays it backwards.

/// The Gate's rates, in beats, from the left of its pad to the right.
pub const GATE_RATES: [f64; 4] = [1.0, 0.5, 0.25, 0.125];
/// The slice Repeater loops, in beats.
pub const REPEAT_LENGTHS: [f64; 4] = [1.0, 0.5, 0.25, 0.125];
/// The slice Reverse plays backwards, in beats.
pub const REVERSE_LENGTHS: [f64; 4] = [2.0, 1.0, 0.5, 0.25];
/// How much of the mix is remembered for Repeater and Reverse, in seconds.
const HISTORY_SECONDS: usize = 4;

/// One pad: whether it is held, and where (0 to 1 across and up).
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Pad {
    pub on: bool,
    pub x: f32,
    pub y: f32,
}

impl Pad {
    fn sanitized(self) -> Self {
        let unit = |v: f32| {
            if v.is_finite() {
                v.clamp(0.0, 1.0)
            } else {
                0.0
            }
        };
        Self {
            on: self.on,
            x: unit(self.x),
            y: unit(self.y),
        }
    }

    /// Which of four steps the pad is at, from left to right.
    pub fn step(self) -> usize {
        ((self.x * 4.0) as usize).min(3)
    }
}

/// The four pads.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Remix {
    pub gate: Pad,
    pub filter: Pad,
    pub repeater: Pad,
    pub reverse: Pad,
}

/// A slice of the history being played again.
#[derive(Clone, Copy, Default)]
struct Slice {
    /// Where the slice ends in the history.
    end: usize,
    position: usize,
    /// The share of it that is heard, moving towards 0 or the pad's height.
    wet: f32,
    engaged: bool,
}

impl Slice {
    /// Takes the slice that ends at `write` when the pad is pressed, and lets it go when the
    /// pad is released.
    fn hold(&mut self, held: bool, write: usize) {
        if held && !self.engaged {
            self.end = write;
            self.position = 0;
        }
        self.engaged = held;
    }
}

/// Applies [`Remix`] to a stereo stream.
pub struct RemixProcessor {
    sample_rate: f32,
    pads: Remix,
    history: Vec<[f32; 2]>,
    write: usize,
    gate_gain: f32,
    /// The filter's state, a pair per channel.
    filter: [[f32; 2]; 2],
    filter_wet: f32,
    repeat: Slice,
    reverse: Slice,
}

impl RemixProcessor {
    /// Allocates the history: make it off the audio thread.
    pub fn new(sample_rate: f32) -> Self {
        let sample_rate = sample_rate.clamp(8_000.0, 384_000.0);
        Self {
            sample_rate,
            pads: Remix::default(),
            history: vec![[0.0; 2]; sample_rate as usize * HISTORY_SECONDS],
            write: 0,
            gate_gain: 1.0,
            filter: [[0.0; 2]; 2],
            filter_wet: 0.0,
            repeat: Slice::default(),
            reverse: Slice::default(),
        }
    }

    pub fn set(&mut self, pads: Remix) {
        self.pads = Remix {
            gate: pads.gate.sanitized(),
            filter: pads.filter.sanitized(),
            repeater: pads.repeater.sanitized(),
            reverse: pads.reverse.sanitized(),
        };
    }

    /// Whether the last frame came out as it went in: no pad held and none fading out.
    pub fn idle(&self) -> bool {
        let p = &self.pads;
        !(p.gate.on || p.filter.on || p.repeater.on || p.reverse.on)
            && self.gate_gain >= 1.0
            && self.filter_wet <= 0.0
            && self.repeat.wet <= 0.0
            && self.reverse.wet <= 0.0
    }

    /// The pitch of the two pole filter (its frequency in Hz and whether it is a high-pass), or
    /// none in the middle of the pad.
    fn sweep(x: f32) -> Option<(f32, bool)> {
        let side = (x - 0.5) * 2.0;
        if side < -0.02 {
            Some((20_000.0 * (100.0f32 / 20_000.0).powf(-side), false))
        } else if side > 0.02 {
            Some((20.0 * (8_000.0f32 / 20.0).powf(side), true))
        } else {
            None
        }
    }

    fn filtered(&mut self, frame: [f32; 2]) -> [f32; 2] {
        let pad = self.pads.filter;
        let sweep = Self::sweep(pad.x).filter(|_| pad.on);
        let step = 1.0 / (0.005 * self.sample_rate);
        let target = if sweep.is_some() { 1.0 } else { 0.0 };
        self.filter_wet += (target - self.filter_wet).clamp(-step, step);
        let Some((hz, high)) = sweep else {
            if self.filter_wet <= 0.0 {
                self.filter = [[0.0; 2]; 2];
            }
            return frame;
        };
        // Zavalishin's topology preserving state variable filter.
        let g = (std::f32::consts::PI * hz.min(self.sample_rate * 0.45) / self.sample_rate).tan();
        let k = 2.0 - 1.8 * pad.y;
        let a = 1.0 / (1.0 + g * (g + k));
        let mut out = frame;
        for (v, state) in out.iter_mut().zip(self.filter.iter_mut()) {
            let input = *v;
            let band = a * (state[0] + g * (input - state[1]));
            let low = state[1] + g * band;
            state[0] = 2.0 * band - state[0];
            state[1] = 2.0 * low - state[1];
            let filtered = if high { input - k * band - low } else { low };
            let filtered = if filtered.is_finite() { filtered } else { 0.0 };
            *v = input + (filtered - input) * self.filter_wet;
        }
        out
    }

    /// Mixes a slice of `length` frames into `frame`, as far as its pad is up.
    #[allow(clippy::too_many_arguments)]
    fn slice(
        history: &[[f32; 2]],
        slice: &mut Slice,
        pad: Pad,
        length: usize,
        backwards: bool,
        step: f32,
        frame: [f32; 2],
    ) -> [f32; 2] {
        let target = if pad.on { pad.y } else { 0.0 };
        slice.wet += (target - slice.wet).clamp(-step, step);
        if slice.wet <= 0.0 {
            return frame;
        }
        let size = history.len();
        let length = length.clamp(1, size);
        if slice.position >= length {
            slice.position = 0;
        }
        let back = if backwards {
            slice.position + 1
        } else {
            length - slice.position
        };
        let old = history[(slice.end + size - back) % size];
        slice.position += 1;
        [
            frame[0] + (old[0] - frame[0]) * slice.wet,
            frame[1] + (old[1] - frame[1]) * slice.wet,
        ]
    }

    /// One frame at `beat`, with `frames_per_beat` frames to a beat.
    pub fn process(&mut self, beat: f64, frames_per_beat: f64, frame: [f32; 2]) -> [f32; 2] {
        let mut out = self.filtered(frame);
        let gate = self.pads.gate;
        let closed = gate.on && (beat / GATE_RATES[gate.step()]).rem_euclid(1.0) >= 0.5;
        let target = if closed { 1.0 - gate.y } else { 1.0 };
        let step = 1.0 / (0.001 * self.sample_rate);
        self.gate_gain += (target - self.gate_gain).clamp(-step, step);
        out = [out[0] * self.gate_gain, out[1] * self.gate_gain];
        self.repeat.hold(self.pads.repeater.on, self.write);
        self.reverse.hold(self.pads.reverse.on, self.write);
        // While a slice plays, the history stands still so that the slice stays as it was.
        let frozen = self.repeat.engaged || self.reverse.engaged;
        if !frozen {
            self.history[self.write] = out;
            self.write = (self.write + 1) % self.history.len();
        }
        let step = 1.0 / (0.003 * self.sample_rate);
        let beats = |b: f64| (b * frames_per_beat.max(1.0)).round() as usize;
        let repeater = self.pads.repeater;
        out = Self::slice(
            &self.history,
            &mut self.repeat,
            repeater,
            beats(REPEAT_LENGTHS[repeater.step()]),
            false,
            step,
            out,
        );
        let reverse = self.pads.reverse;
        Self::slice(
            &self.history,
            &mut self.reverse,
            reverse,
            beats(REVERSE_LENGTHS[reverse.step()]),
            true,
            step,
            out,
        )
    }
}

#[cfg(test)]
mod tests;
