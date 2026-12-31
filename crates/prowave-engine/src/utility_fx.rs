//! Native stereo utility and dynamics inserts. All buffers are created before playback; the
//! audio-thread operations, including parameter changes and reset, never allocate.
use crate::fx::{Biquad, Shape, MAX_FX_PARAMS};
use std::f32::consts::TAU;

pub const MAX_SAMPLE_DELAY: usize = 4096;
const BUFFER: usize = MAX_SAMPLE_DELAY * 2;

#[derive(Clone, Debug)]
pub(crate) enum UtilityState {
    Gain {
        gain: f32,
        balance: f32,
        mono: bool,
        flip: [bool; 2],
        swap: bool,
    },
    Tremolo {
        phase: f32,
        increment: f32,
        depth: f32,
        shape: u8,
        stereo: f32,
        mix: f32,
    },
    SampleDelay {
        lines: [Vec<f32>; 2],
        pos: usize,
        delay: [usize; 2],
    },
    Spread {
        high: Biquad,
        width: f32,
        bass_mono: f32,
        gain: f32,
    },
    Expander {
        detector: Detector,
        threshold: f32,
        ratio: f32,
        range: f32,
        gain: f32,
    },
    DeEsser {
        band: [Biquad; 2],
        detector: Detector,
        threshold: f32,
        ratio: f32,
        range: f32,
        listen: bool,
    },
}
#[derive(Clone, Copy, Debug)]
pub(crate) struct Detector {
    level: f32,
    attack: f32,
    release: f32,
    reduction: f32,
}
impl Detector {
    fn new() -> Self {
        Self {
            level: 0.0,
            attack: 1.0,
            release: 1.0,
            reduction: 0.0,
        }
    }
    fn retune(&mut self, attack: f32, release: f32, sr: f32) {
        self.attack = 1.0 - (-1000.0 / (attack * sr)).exp();
        self.release = 1.0 - (-1000.0 / (release * sr)).exp();
    }
    fn measure(&mut self, peak: f32) -> f32 {
        let coeff = if peak > self.level {
            self.attack
        } else {
            self.release
        };
        self.level += (peak - self.level) * coeff;
        20.0 * self.level.max(1e-8).log10()
    }
    fn reset(&mut self) {
        self.level = 0.0;
        self.reduction = 0.0;
    }
}
fn db_gain(db: f32) -> f32 {
    10.0f32.powf(db / 20.0)
}
fn wave(shape: u8, phase: f32) -> f32 {
    let sine = (phase * TAU).sin();
    match shape {
        1 => 2.0 / std::f32::consts::PI * sine.asin(),
        2 => (4.0 * sine).tanh() / 4.0f32.tanh(),
        _ => sine,
    }
}
/// The native Tremolo's amplitude multiplier across one cycle, peak gain always unity.
pub fn tremolo_gain(shape: u8, phase: f32, depth: f32) -> f32 {
    1.0 - depth.clamp(0.0, 1.0) * (1.0 - wave(shape, phase)) * 0.5
}
/// Static downward-expander output level, before output trim. At or above threshold it is unity.
pub fn expander_out_db(level: f32, threshold: f32, ratio: f32, range: f32) -> f32 {
    level - ((threshold - level).max(0.0) * (ratio.max(1.0) - 1.0)).min(range.max(0.0))
}
/// Static side-chain gain reduction of the De-Esser at a band level in dB.
pub fn deesser_reduction_db(level: f32, threshold: f32, ratio: f32, range: f32) -> f32 {
    ((level - threshold).max(0.0) * (1.0 - 1.0 / ratio.max(1.0))).min(range.max(0.0))
}
/// Response of the De-Esser's side-chain band at the given frequencies, for the editor only.
pub fn deesser_band_db(center: f32, q: f32, freqs: &[f32], sr: f32) -> Vec<f32> {
    let band = Biquad::make(Shape::Band, center, q, 0.0, sr);
    freqs.iter().map(|&f| band.response_db(f, sr)).collect()
}

impl UtilityState {
    pub(crate) fn gain() -> Self {
        Self::Gain {
            gain: 1.0,
            balance: 0.0,
            mono: false,
            flip: [false; 2],
            swap: false,
        }
    }
    pub(crate) fn tremolo() -> Self {
        Self::Tremolo {
            phase: 0.0,
            increment: 0.0,
            depth: 0.0,
            shape: 0,
            stereo: 0.0,
            mix: 1.0,
        }
    }
    pub(crate) fn delay() -> Self {
        Self::SampleDelay {
            lines: [vec![0.0; BUFFER], vec![0.0; BUFFER]],
            pos: 0,
            delay: [0; 2],
        }
    }
    pub(crate) fn spread() -> Self {
        Self::Spread {
            high: Biquad::unity(),
            width: 1.0,
            bass_mono: 0.0,
            gain: 1.0,
        }
    }
    pub(crate) fn expander() -> Self {
        Self::Expander {
            detector: Detector::new(),
            threshold: -30.0,
            ratio: 1.0,
            range: 0.0,
            gain: 1.0,
        }
    }
    pub(crate) fn deesser() -> Self {
        Self::DeEsser {
            band: [Biquad::unity(); 2],
            detector: Detector::new(),
            threshold: -20.0,
            ratio: 1.0,
            range: 0.0,
            listen: false,
        }
    }

    pub(crate) fn retune(&mut self, p: &[f32; MAX_FX_PARAMS], sr: f32) {
        match self {
            Self::Gain {
                gain,
                balance,
                mono,
                flip,
                swap,
            } => {
                *gain = db_gain(p[0]);
                *balance = p[1] * 0.01;
                *mono = p[2] >= 0.5;
                *flip = [p[3] >= 0.5, p[4] >= 0.5];
                *swap = p[5] >= 0.5;
            }
            Self::Tremolo {
                increment,
                depth,
                shape,
                stereo,
                mix,
                ..
            } => {
                *increment = p[0] / sr;
                *depth = p[1] * 0.01;
                *shape = p[2].round() as u8;
                *stereo = p[3] / 360.0;
                *mix = p[4] * 0.01;
            }
            Self::SampleDelay { delay, .. } => {
                *delay = [p[0].round() as usize, p[1].round() as usize]
            }
            Self::Spread {
                high,
                width,
                bass_mono,
                gain,
            } => {
                *high = high.retuned(Biquad::make(Shape::High, p[1], 0.707, 0.0, sr));
                *width = p[0] * 0.01;
                *bass_mono = p[2] * 0.01;
                *gain = db_gain(p[3]);
            }
            Self::Expander {
                detector,
                threshold,
                ratio,
                range,
                gain,
            } => {
                *threshold = p[0];
                *ratio = p[1];
                *range = p[2];
                detector.retune(p[3], p[4], sr);
                *gain = db_gain(p[5]);
            }
            Self::DeEsser {
                band,
                detector,
                threshold,
                ratio,
                range,
                listen,
            } => {
                let filter = Biquad::make(Shape::Band, p[0], p[1], 0.0, sr);
                for ch in band {
                    *ch = ch.retuned(filter);
                }
                *threshold = p[2];
                *ratio = p[3];
                *range = p[4];
                detector.retune(p[5], p[6], sr);
                *listen = p[7] >= 0.5;
            }
        }
    }

    pub(crate) fn process(&mut self, mut l: f32, mut r: f32) -> (f32, f32) {
        match self {
            Self::Gain {
                gain,
                balance,
                mono,
                flip,
                swap,
            } => {
                if flip[0] {
                    l = -l;
                }
                if flip[1] {
                    r = -r;
                }
                if *swap {
                    std::mem::swap(&mut l, &mut r);
                }
                if *mono {
                    let m = (l + r) * 0.5;
                    l = m;
                    r = m;
                }
                (
                    l * *gain * (1.0 - (*balance).max(0.0)),
                    r * *gain * (1.0 - (-*balance).max(0.0)),
                )
            }
            Self::Tremolo {
                phase,
                increment,
                depth,
                shape,
                stereo,
                mix,
            } => {
                let gl = 1.0 - *mix * (1.0 - tremolo_gain(*shape, *phase, *depth));
                let gr = 1.0 - *mix * (1.0 - tremolo_gain(*shape, *phase + *stereo, *depth));
                *phase = (*phase + *increment).fract();
                (l * gl, r * gr)
            }
            Self::SampleDelay { lines, pos, delay } => {
                lines[0][*pos] = l;
                lines[1][*pos] = r;
                let out = (
                    lines[0][pos.wrapping_sub(delay[0]) & (BUFFER - 1)],
                    lines[1][pos.wrapping_sub(delay[1]) & (BUFFER - 1)],
                );
                *pos = (*pos + 1) & (BUFFER - 1);
                out
            }
            Self::Spread {
                high,
                width,
                bass_mono,
                gain,
            } => {
                let mid = (l + r) * 0.5;
                let side = (l - r) * 0.5;
                // Filter only the side component, making the mono sum invariant.
                let treble = high.tick(side);
                let side = (side * (1.0 - *bass_mono) + treble * *bass_mono) * *width;
                ((mid + side) * *gain, (mid - side) * *gain)
            }
            Self::Expander {
                detector,
                threshold,
                ratio,
                range,
                gain,
            } => {
                let level = detector.measure(l.abs().max(r.abs()));
                detector.reduction = level - expander_out_db(level, *threshold, *ratio, *range);
                let g = db_gain(-detector.reduction) * *gain;
                (l * g, r * g)
            }
            Self::DeEsser {
                band,
                detector,
                threshold,
                ratio,
                range,
                listen,
            } => {
                let bl = band[0].tick(l);
                let br = band[1].tick(r);
                let level = detector.measure(bl.abs().max(br.abs()));
                detector.reduction = deesser_reduction_db(level, *threshold, *ratio, *range);
                if *listen {
                    (bl, br)
                } else {
                    // Remove the attenuated portion of the sibilant band, leaving the rest dry.
                    let cut = 1.0 - db_gain(-detector.reduction);
                    (l - bl * cut, r - br * cut)
                }
            }
        }
    }

    pub(crate) fn reduction_db(&self) -> f32 {
        match self {
            Self::Expander { detector, .. } | Self::DeEsser { detector, .. } => detector.reduction,
            _ => 0.0,
        }
    }
    pub(crate) fn reset(&mut self) {
        match self {
            Self::Tremolo { phase, .. } => *phase = 0.0,
            Self::SampleDelay { lines, pos, .. } => {
                for ch in lines {
                    ch.fill(0.0);
                }
                *pos = 0;
            }
            Self::Spread { high, .. } => *high = high.cleared(),
            Self::Expander { detector, .. } => detector.reset(),
            Self::DeEsser { band, detector, .. } => {
                for ch in band {
                    *ch = ch.cleared();
                }
                detector.reset();
            }
            Self::Gain { .. } => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Fx, FxKind};
    const SR: f32 = 48000.0;
    fn fx(kind: FxKind, changes: &[(usize, f32)]) -> Fx {
        let mut p = kind.defaults();
        for &(i, v) in changes {
            p[i] = v;
        }
        Fx::new(kind, p, false, SR)
    }
    #[test]
    fn gain_unity_phase_swap_mono_and_balance() {
        let mut g = fx(FxKind::Gain, &[]);
        assert_eq!(g.process(0.3, -0.6), (0.3, -0.6));
        let mut g = fx(FxKind::Gain, &[(3, 1.0), (5, 1.0)]);
        assert_eq!(g.process(0.3, 0.6), (0.6, -0.3));
        let mut g = fx(FxKind::Gain, &[(2, 1.0), (1, 100.0)]);
        assert_eq!(g.process(0.5, 0.25), (0.0, 0.375));
        let mut g = fx(FxKind::Gain, &[(0, 6.0206)]);
        assert!((g.process(0.25, 0.25).0 - 0.5).abs() < 1e-5);
    }
    #[test]
    fn sample_delay_is_independent_and_exact_including_zero_and_reset() {
        let mut d = fx(FxKind::SampleDelay, &[(0, 0.0), (1, 7.0)]);
        for i in 0..16 {
            let signal = if i == 0 { 1.0 } else { 0.0 };
            assert_eq!(
                d.process(signal, signal),
                (
                    if i == 0 { 1.0 } else { 0.0 },
                    if i == 7 { 1.0 } else { 0.0 }
                )
            );
        }
        let mut d = fx(
            FxKind::SampleDelay,
            &[(0, MAX_SAMPLE_DELAY as f32), (1, 1.0)],
        );
        for i in 0..=MAX_SAMPLE_DELAY {
            let signal = if i == 0 { 1.0 } else { 0.0 };
            assert_eq!(
                d.process(signal, signal),
                (
                    if i == MAX_SAMPLE_DELAY { 1.0 } else { 0.0 },
                    if i == 1 { 1.0 } else { 0.0 }
                )
            );
        }
        d.process(1.0, 1.0);
        d.reset();
        for _ in 0..=MAX_SAMPLE_DELAY {
            assert_eq!(d.process(0.0, 0.0), (0.0, 0.0));
        }
    }
    #[test]
    fn tremolo_depth_zero_is_unity_and_stereo_phase_separates_lfo() {
        let mut t = fx(FxKind::Tremolo, &[(1, 0.0)]);
        for _ in 0..100 {
            assert_eq!(t.process(0.5, 0.25), (0.5, 0.25));
        }
        let mut t = fx(FxKind::Tremolo, &[(0, 10.0), (1, 100.0), (3, 180.0)]);
        for _ in 0..4800 {
            let (l, r) = t.process(1.0, 1.0);
            assert!((0.0..=1.0).contains(&l));
            assert!((l + r - 1.0).abs() < 1e-4);
        }
        for shape in 0..3 {
            assert!((tremolo_gain(shape, 0.25, 1.0) - 1.0).abs() < 1e-5);
            assert!(tremolo_gain(shape, 0.75, 1.0).abs() < 1e-5);
        }
    }
    #[test]
    fn spread_preserves_mid_and_width_zero_is_mono() {
        let mut s = fx(FxKind::StereoSpread, &[]);
        assert!((s.process(0.5, -0.3).0 - 0.5).abs() < 1e-6);
        let mut s = fx(FxKind::StereoSpread, &[(0, 0.0)]);
        let (l, r) = s.process(0.7, -0.3);
        assert!((l - 0.2).abs() < 1e-6 && l == r);
        let mut s = fx(FxKind::StereoSpread, &[(0, 200.0), (1, 160.0), (2, 100.0)]);
        let mut low = 0.0;
        for i in 0..48000 {
            let x = (i as f32 * TAU * 30.0 / SR).sin();
            let (l, r) = s.process(x, -x);
            assert!((l + r).abs() < 1e-5);
            if i > 24000 {
                low += l * l;
            }
        }
        assert!(low / 24000.0 < 0.08);
    }
    #[test]
    fn expander_static_curve_and_stereo_link() {
        assert_eq!(expander_out_db(-40.0, -20.0, 2.0, 30.0), -60.0);
        assert_eq!(expander_out_db(-70.0, -20.0, 2.0, 30.0), -100.0);
        assert_eq!(expander_out_db(-10.0, -20.0, 2.0, 30.0), -10.0);
        let mut e = fx(
            FxKind::Expander,
            &[(0, -20.0), (1, 2.0), (3, 1.0), (4, 10.0)],
        );
        let mut out = (0.0, 0.0);
        for _ in 0..10000 {
            out = e.process(0.01, 0.005);
        }
        assert!((out.0 - 0.001).abs() < 0.0001);
        assert!((out.0 - 2.0 * out.1).abs() < 1e-6);
        for _ in 0..10000 {
            out = e.process(0.5, 0.25);
        }
        assert!((out.0 - 0.5).abs() < 1e-4);
    }
    #[test]
    fn deesser_attenuates_sibilant_band_but_preserves_low_tone() {
        let measure = |freq: f32| {
            let mut d = fx(
                FxKind::DeEsser,
                &[(0, 6000.0), (1, 3.0), (2, -30.0), (3, 8.0), (4, 18.0)],
            );
            let mut total = 0.0;
            let mut src = 0.0;
            for i in 0..48000 {
                let x = 0.7 * (i as f32 * TAU * freq / SR).sin();
                let (l, r) = d.process(x, x);
                assert!((l - r).abs() < 1e-6);
                if i > 24000 {
                    total += l * l;
                    src += x * x;
                }
            }
            (total / src).sqrt()
        };
        assert!(measure(6000.0) < 0.6);
        assert!(measure(200.0) > 0.95);
        assert_eq!(deesser_reduction_db(-5.0, -20.0, 4.0, 6.0), 6.0);
    }
    #[test]
    fn all_new_inserts_are_finite_and_rt_allocation_free_at_parameter_extremes() {
        for kind in FxKind::UTILITY {
            let mut effect = fx(kind, &[]);
            let mut low = kind.defaults();
            let mut high = low;
            for (i, p) in kind.params().iter().enumerate() {
                low[i] = p.min;
                high[i] = p.max;
            }
            assert_no_alloc::assert_no_alloc(|| {
                for values in [low, high, kind.defaults()] {
                    effect.set(values, false);
                    for i in 0..1024 {
                        let x = (i as f32 * TAU * 440.0 / SR).sin() * 0.5;
                        let (l, r) = effect.process(x, -x);
                        assert!(l.is_finite() && r.is_finite());
                    }
                    effect.reset();
                }
            });
        }
    }
}
