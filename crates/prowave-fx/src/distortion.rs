//! Distortion II and Bitcrusher (Logic: Distortion II, Bitcrusher).
use crate::dsp::{db_to_gain, Biquad, Halfband, Shape, Smooth, HALFBAND_PAIR_LATENCY};
use crate::{p, pl, ParamInfo, Processor};

pub mod dist {
    pub const PRE_GAIN: usize = 0;
    pub const DRIVE: usize = 1;
    pub const TONE: usize = 2;
    pub const TYPE: usize = 3;
    pub const OUTPUT: usize = 4;
    pub const MIX: usize = 5;
}

pub const DIST_PARAMS: [ParamInfo; 6] = [
    p("PreGain", 0.0, 40.0, 0.0, "dB"),
    p("Drive", 0.0, 100.0, 40.0, "%"),
    pl("Tone", 200.0, 20_000.0, 4_000.0, "Hz"),
    p("Type", 0.0, 2.0, 0.0, ""),
    p("Output", -40.0, 12.0, -8.0, "dB"),
    p("Mix", 0.0, 100.0, 100.0, "%"),
];

pub const DIST_TYPES: [&str; 3] = ["Growl", "Bity", "Nasty"];

#[derive(Debug, Clone)]
pub struct Distortion2 {
    sr: f32,
    v: [f32; 6],
    up: [Halfband; 2],
    down: [Halfband; 2],
    pre: [Biquad; 2],
    tone: [Biquad; 2],
    dc_in: [f32; 2],
    dc_out: [f32; 2],
    dry: [crate::dsp::Line; 2],
    pre_gain: Smooth,
    output: Smooth,
}

impl Distortion2 {
    pub fn new(sr: f32) -> Self {
        let mut s = Self {
            sr,
            v: std::array::from_fn(|i| DIST_PARAMS[i].default),
            up: Default::default(),
            down: Default::default(),
            pre: [Biquad::unity(); 2],
            tone: [Biquad::unity(); 2],
            dc_in: [0.0; 2],
            dc_out: [0.0; 2],
            dry: [
                crate::dsp::Line::new(HALFBAND_PAIR_LATENCY),
                crate::dsp::Line::new(HALFBAND_PAIR_LATENCY),
            ],
            pre_gain: Smooth::default(),
            output: Smooth::default(),
        };
        s.pre_gain.time(10.0, sr);
        s.output.time(10.0, sr);
        s.retune();
        s
    }

    fn retune(&mut self) {
        let v = self.v;
        let kind = v[dist::TYPE].round() as i32;
        // Each type is coloured by a filter in front of the clipper.
        let (shape, hz, q, gain) = match kind {
            1 => (Shape::Peak, 2_200.0, 0.7, 6.0),
            2 => (Shape::High, 250.0, 0.7, 0.0),
            _ => (Shape::LowShelf, 300.0, 0.7, 6.0),
        };
        for ch in 0..2 {
            self.pre[ch] = self.pre[ch].retuned(Biquad::make(shape, hz, q, gain, self.sr));
            self.tone[ch] =
                self.tone[ch].retuned(Biquad::make(Shape::Low, v[dist::TONE], 0.7, 0.0, self.sr));
        }
        self.pre_gain.aim(db_to_gain(v[dist::PRE_GAIN]));
        self.output.aim(db_to_gain(v[dist::OUTPUT]));
    }
}

/// The three clipping characters.
#[inline]
fn shaper(kind: i32, x: f32) -> f32 {
    match kind {
        // Soft with a little even-harmonic asymmetry.
        0 => (x + 0.15).tanh() - 0.148_885_1,
        // Cubic soft clip with a hard knee.
        1 => {
            let c = x.clamp(-1.0, 1.0);
            1.5 * (c - c * c * c / 3.0)
        }
        // Folded: the peaks turn back.
        _ => (x * 1.2).sin().mul_add(0.6, 0.4 * x.tanh()),
    }
}

impl Processor for Distortion2 {
    fn set(&mut self, v: &[f32]) {
        for (slot, x) in self.v.iter_mut().zip(v) {
            *slot = *x;
        }
        self.retune();
    }

    fn process(&mut self, l: f32, r: f32, _key: Option<(f32, f32)>) -> (f32, f32) {
        let v = self.v;
        let kind = v[dist::TYPE].round() as i32;
        let drive = db_to_gain(v[dist::DRIVE] * 0.4);
        let pre = self.pre_gain.next();
        let gain = self.output.next();
        let mix = v[dist::MIX] / 100.0;
        let input = [l, r];
        let mut out = [0.0f32; 2];
        for ch in 0..2 {
            let x = self.pre[ch].tick(input[ch] * pre);
            let y = Halfband::oversample(&mut self.up[ch], &mut self.down[ch], x, |s| {
                shaper(kind, s * drive)
            });
            let dc = y - self.dc_in[ch] + 0.995 * self.dc_out[ch];
            self.dc_in[ch] = y;
            self.dc_out[ch] = dc;
            let wet = self.tone[ch].tick(dc) * gain;
            self.dry[ch].push(input[ch]);
            let dry = self.dry[ch].read(HALFBAND_PAIR_LATENCY as f32);
            out[ch] = dry * (1.0 - mix) + wet * mix;
        }
        (out[0], out[1])
    }

    fn reset(&mut self) {
        self.up.iter_mut().for_each(Halfband::clear);
        self.down.iter_mut().for_each(Halfband::clear);
        self.pre.iter_mut().for_each(|b| *b = b.cleared());
        self.tone.iter_mut().for_each(|b| *b = b.cleared());
        self.dry.iter_mut().for_each(crate::dsp::Line::clear);
        self.dc_in = [0.0; 2];
        self.dc_out = [0.0; 2];
        self.pre_gain.reset();
        self.output.reset();
    }

    fn clone_box(&self) -> Box<dyn Processor> {
        Box::new(self.clone())
    }
}

pub mod crush {
    pub const DRIVE: usize = 0;
    pub const RESOLUTION: usize = 1;
    pub const DOWNSAMPLING: usize = 2;
    pub const MODE: usize = 3;
    pub const CLIP_LEVEL: usize = 4;
    pub const MIX: usize = 5;
    pub const OUTPUT: usize = 6;
}

pub const CRUSH_PARAMS: [ParamInfo; 7] = [
    p("Drive", 0.0, 40.0, 0.0, "dB"),
    p("Resolution", 1.0, 24.0, 12.0, "bit"),
    p("Downsampling", 1.0, 40.0, 4.0, "x"),
    p("Mode", 0.0, 2.0, 0.0, ""),
    p("Clip Level", -24.0, 0.0, 0.0, "dB"),
    p("Mix", 0.0, 100.0, 100.0, "%"),
    p("Output", -24.0, 12.0, 0.0, "dB"),
];

pub const CRUSH_MODES: [&str; 3] = ["Clip", "Fold", "Wrap"];

#[derive(Debug, Clone)]
pub struct Bitcrusher {
    v: [f32; 7],
    held: [f32; 2],
    count: f32,
    drive: Smooth,
    output: Smooth,
}

impl Bitcrusher {
    pub fn new(sr: f32) -> Self {
        let mut s = Self {
            v: std::array::from_fn(|i| CRUSH_PARAMS[i].default),
            held: [0.0; 2],
            count: 0.0,
            drive: Smooth::default(),
            output: Smooth::default(),
        };
        s.drive.time(10.0, sr);
        s.output.time(10.0, sr);
        let v = s.v;
        s.set(&v);
        s
    }
}

/// Puts `x` inside ±`c` by clipping, folding back or wrapping round.
#[inline]
fn limit(x: f32, c: f32, mode: i32) -> f32 {
    if x.abs() <= c {
        return x;
    }
    match mode {
        1 => {
            // Triangle fold with period 4c.
            let p = (x + c).rem_euclid(4.0 * c);
            if p <= 2.0 * c {
                p - c
            } else {
                3.0 * c - p
            }
        }
        2 => (x + c).rem_euclid(2.0 * c) - c,
        _ => x.clamp(-c, c),
    }
}

impl Processor for Bitcrusher {
    fn set(&mut self, v: &[f32]) {
        for (slot, x) in self.v.iter_mut().zip(v) {
            *slot = *x;
        }
        self.drive.aim(db_to_gain(self.v[crush::DRIVE]));
        self.output.aim(db_to_gain(self.v[crush::OUTPUT]));
    }

    fn process(&mut self, l: f32, r: f32, _key: Option<(f32, f32)>) -> (f32, f32) {
        let v = self.v;
        let drive = self.drive.next();
        let gain = self.output.next();
        let ceiling = db_to_gain(v[crush::CLIP_LEVEL]).max(1e-3);
        let mode = v[crush::MODE].round() as i32;
        let steps = 2f32.powf(v[crush::RESOLUTION] - 1.0);
        self.count += 1.0;
        let fresh = self.count >= v[crush::DOWNSAMPLING];
        if fresh {
            self.count -= v[crush::DOWNSAMPLING];
        }
        let mix = v[crush::MIX] / 100.0;
        let input = [l, r];
        let mut out = [0.0f32; 2];
        for ch in 0..2 {
            if fresh {
                let x = limit(input[ch] * drive, ceiling, mode);
                self.held[ch] = if v[crush::RESOLUTION] >= 23.5 {
                    x
                } else {
                    (x * steps).round() / steps
                };
            }
            out[ch] = (input[ch] * (1.0 - mix) + self.held[ch] * mix) * gain;
        }
        (out[0], out[1])
    }

    fn reset(&mut self) {
        self.held = [0.0; 2];
        self.count = 0.0;
        self.drive.reset();
        self.output.reset();
    }

    fn clone_box(&self) -> Box<dyn Processor> {
        Box::new(self.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{rms, run_mono, sine, tone, with};

    #[test]
    fn distortion_adds_harmonics_and_keeps_the_level_bounded() {
        for kind in 0..3 {
            let mut fx = with(
                Distortion2::new(48_000.0),
                &DIST_PARAMS,
                &[
                    (dist::DRIVE, 90.0),
                    (dist::TYPE, kind as f32),
                    (dist::PRE_GAIN, 12.0),
                ],
            );
            let out = run_mono(&mut fx, &sine(300.0, 1.0, 0.5, 48_000.0));
            let tail = &out[24_000..];
            assert!(tone(tail, 900.0, 48_000.0) > 0.01, "type {kind}");
            assert!(
                rms(tail) < 1.5 && rms(tail) > 0.01,
                "type {kind} {}",
                rms(tail)
            );
        }
    }

    #[test]
    fn one_bit_resolution_leaves_three_levels_and_downsampling_holds_samples() {
        let mut fx = with(
            Bitcrusher::new(48_000.0),
            &CRUSH_PARAMS,
            &[(crush::RESOLUTION, 1.0), (crush::DOWNSAMPLING, 1.0)],
        );
        let out = run_mono(&mut fx, &sine(100.0, 0.1, 0.9, 48_000.0));
        assert!(
            out.iter().all(|x| [-1.0f32, 0.0, 1.0].contains(x)),
            "{:?}",
            &out[..5]
        );
        let mut fx = with(
            Bitcrusher::new(48_000.0),
            &CRUSH_PARAMS,
            &[(crush::RESOLUTION, 24.0), (crush::DOWNSAMPLING, 8.0)],
        );
        let out = run_mono(&mut fx, &sine(100.0, 0.1, 0.9, 48_000.0));
        let changes = out.windows(2).filter(|w| w[0] != w[1]).count();
        assert!(changes < out.len() / 7, "{changes}");
    }

    #[test]
    fn the_three_limit_modes_differ() {
        assert_eq!(limit(1.5, 1.0, 0), 1.0);
        assert!((limit(1.5, 1.0, 1) - 0.5).abs() < 1e-6);
        assert!((limit(1.5, 1.0, 2) + 0.5).abs() < 1e-6);
        assert_eq!(limit(0.5, 1.0, 1), 0.5);
    }
}
