//! Shared helpers of the tests.
use crate::{ParamInfo, Processor};

pub fn sine(hz: f32, secs: f32, amp: f32, sr: f32) -> Vec<f32> {
    (0..(secs * sr) as usize)
        .map(|i| amp * (std::f32::consts::TAU * hz * i as f32 / sr).sin())
        .collect()
}

pub fn rms(x: &[f32]) -> f32 {
    (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
}

/// A processor with `params` at their defaults except `set`.
pub fn with<P: Processor>(mut fx: P, params: &[ParamInfo], set: &[(usize, f32)]) -> P {
    let mut v: Vec<f32> = params.iter().map(|p| p.default).collect();
    v.resize(64, 0.0);
    for &(i, x) in set {
        v[i] = x;
    }
    fx.set(&v);
    fx.reset();
    fx
}

/// Both inputs the same, the left output.
pub fn run_mono<P: Processor>(fx: &mut P, input: &[f32]) -> Vec<f32> {
    input.iter().map(|&x| fx.process(x, x, None).0).collect()
}

/// The level of frequency `hz` in `x` (a single-bin Fourier transform), as an amplitude.
pub fn tone(x: &[f32], hz: f32, sr: f32) -> f32 {
    let (mut re, mut im, mut w) = (0.0f64, 0.0f64, 0.0f64);
    let n = x.len().max(1);
    for (i, &v) in x.iter().enumerate() {
        let a = std::f64::consts::TAU * f64::from(hz) * i as f64 / f64::from(sr);
        let h = 0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / n as f64).cos();
        re += f64::from(v) * h * a.cos();
        im += f64::from(v) * h * a.sin();
        w += h;
    }
    (2.0 * (re * re + im * im).sqrt() / w) as f32
}
