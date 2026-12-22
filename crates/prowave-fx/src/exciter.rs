//! Exciter: new harmonics made from the top of the sound and added back (Logic: Exciter).
use crate::dsp::{db_to_gain, Biquad, Shape, Smooth};
use crate::{p, pl, ParamInfo, Processor};

pub mod idx {
    pub const FREQUENCY: usize = 0;
    pub const HARMONICS: usize = 1;
    pub const COLOR: usize = 2;
    pub const DRY_SIGNAL: usize = 3;
    pub const INPUT: usize = 4;
}

pub const PARAMS: [ParamInfo; 5] = [
    pl("Frequency", 1_000.0, 16_000.0, 6_000.0, "Hz"),
    p("Harmonics", 0.0, 100.0, 40.0, "%"),
    p("Color", 0.0, 1.0, 0.0, ""),
    p("Dry Signal", 0.0, 1.0, 1.0, ""),
    p("Input", -24.0, 12.0, 0.0, "dB"),
];

pub const COLORS: [&str; 2] = ["Color 1", "Color 2"];

#[derive(Debug, Clone)]
pub struct Exciter {
    sr: f32,
    v: [f32; 5],
    split: [[Biquad; 2]; 2],
    post: [[Biquad; 2]; 2],
    amount: Smooth,
    input: Smooth,
}

impl Exciter {
    pub fn new(sr: f32) -> Self {
        let mut s = Self {
            sr,
            v: std::array::from_fn(|i| PARAMS[i].default),
            split: [[Biquad::unity(); 2]; 2],
            post: [[Biquad::unity(); 2]; 2],
            amount: Smooth::default(),
            input: Smooth::default(),
        };
        s.amount.time(10.0, sr);
        s.input.time(10.0, sr);
        let v = s.v;
        s.set(&v);
        s
    }
}

impl Processor for Exciter {
    fn set(&mut self, v: &[f32]) {
        for (slot, x) in self.v.iter_mut().zip(v) {
            *slot = *x;
        }
        let hz = self.v[idx::FREQUENCY];
        for ch in 0..2 {
            for k in 0..2 {
                self.split[ch][k] =
                    self.split[ch][k].retuned(Biquad::make(Shape::High, hz, 0.707, 0.0, self.sr));
                self.post[ch][k] =
                    self.post[ch][k].retuned(Biquad::make(Shape::High, hz, 0.707, 0.0, self.sr));
            }
        }
        self.amount.aim(self.v[idx::HARMONICS] / 100.0);
        self.input.aim(db_to_gain(self.v[idx::INPUT]));
    }

    fn process(&mut self, l: f32, r: f32, _key: Option<(f32, f32)>) -> (f32, f32) {
        let color2 = self.v[idx::COLOR] >= 0.5;
        let dry = self.v[idx::DRY_SIGNAL] >= 0.5;
        let amount = self.amount.next();
        let gain = self.input.next();
        let input = [l * gain, r * gain];
        let mut out = [0.0f32; 2];
        for ch in 0..2 {
            let mut band = input[ch];
            for f in self.split[ch].iter_mut() {
                band = f.tick(band);
            }
            // Colour 1 makes mostly odd harmonics, colour 2 adds even ones (rectification).
            let mut made = if color2 {
                (band * 6.0).tanh() * 0.3 + (band.abs() * 6.0).tanh() * 0.3
            } else {
                (band * 8.0).tanh() * 0.5
            };
            for f in self.post[ch].iter_mut() {
                made = f.tick(made);
            }
            out[ch] = if dry { input[ch] } else { 0.0 } + made * amount;
        }
        (out[0], out[1])
    }

    fn reset(&mut self) {
        self.split
            .iter_mut()
            .flatten()
            .chain(self.post.iter_mut().flatten())
            .for_each(|b| *b = b.cleared());
        self.amount.reset();
        self.input.reset();
    }

    fn clone_box(&self) -> Box<dyn Processor> {
        Box::new(self.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{run_mono, sine, tone, with};

    #[test]
    fn it_adds_harmonics_above_the_tone_only_from_the_top_band() {
        let mut fx = with(
            Exciter::new(48_000.0),
            &PARAMS,
            &[(idx::HARMONICS, 100.0), (idx::FREQUENCY, 3_000.0)],
        );
        let out = run_mono(&mut fx, &sine(5_000.0, 0.5, 0.3, 48_000.0));
        assert!(tone(&out[12_000..], 15_000.0, 48_000.0) > 0.01);
        // A low tone below the split makes almost nothing.
        let mut fx = with(Exciter::new(48_000.0), &PARAMS, &[(idx::HARMONICS, 100.0)]);
        let input = sine(200.0, 0.5, 0.3, 48_000.0);
        let out = run_mono(&mut fx, &input);
        let diff: f32 = out
            .iter()
            .zip(&input)
            .skip(12_000)
            .map(|(a, b)| (a - b).abs())
            .fold(0.0, f32::max);
        assert!(diff < 0.01, "{diff}");
    }
}
