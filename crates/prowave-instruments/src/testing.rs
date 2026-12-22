//! Measurements the instrument tests share.
use crate::Instrument;

pub const SR: f32 = 48_000.0;

/// Renders `frames` of the left channel.
pub fn render(inst: &mut dyn Instrument, frames: usize) -> Vec<f32> {
    (0..frames).map(|_| inst.render().0).collect()
}

/// Level of the sine at `hz` in `x` (a single-bin Fourier transform with a Hann window).
pub fn level_at(x: &[f32], hz: f32) -> f32 {
    let (mut re, mut im, mut win) = (0f64, 0f64, 0f64);
    let n = x.len() as f64;
    for (i, v) in x.iter().enumerate() {
        let w = 0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / n).cos();
        let a = std::f64::consts::TAU * f64::from(hz) * i as f64 / f64::from(SR);
        re += f64::from(*v) * w * a.cos();
        im += f64::from(*v) * w * a.sin();
        win += w;
    }
    (2.0 * (re * re + im * im).sqrt() / win) as f32
}

/// The loudest frequency between `lo` and `hi` Hz, to about 0.2 %.
pub fn peak_hz(x: &[f32], lo: f32, hi: f32) -> f32 {
    let mut best = (0.0, lo);
    let mut hz = lo;
    while hz <= hi {
        let v = level_at(x, hz);
        if v > best.0 {
            best = (v, hz);
        }
        hz *= 1.002;
    }
    best.1
}

pub fn rms(x: &[f32]) -> f32 {
    (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
}

/// How much of the sound is above `hz`: the RMS after a highpass, over the RMS.
pub fn brightness(x: &[f32], hz: f32) -> f32 {
    let mut f = crate::filter::Svf::default();
    let c = crate::filter::SvfCoefs::new(hz, 0.0, SR);
    let high: Vec<f32> = x.iter().map(|v| f.tick(*v, &c).high).collect();
    rms(&high) / rms(x).max(1e-9)
}
