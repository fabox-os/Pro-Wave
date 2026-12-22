//! Drive and dynamics pedals.
// The channel (or line) number indexes several arrays at once.
#![allow(clippy::needless_range_loop)]

use super::slot::Slot;
use crate::dsp::{db_to_gain, one_pole, Biquad};

/// `ln(cosh(x))`, the integral of tanh, without overflow.
fn log_cosh(x: f32) -> f32 {
    let a = x.abs();
    a + (-2.0 * a).exp().ln_1p() - std::f32::consts::LN_2
}

/// tanh with first-order antiderivative anti-aliasing: the average of the curve between the
/// last input and this one, which folds far fewer harmonics back.
#[inline]
pub fn soft(x: f32, last: &mut f32) -> f32 {
    let prev = std::mem::replace(last, x);
    let d = x - prev;
    if d.abs() < 1e-3 {
        (0.5 * (x + prev)).tanh()
    } else {
        (log_cosh(x) - log_cosh(prev)) / d
    }
}

/// A hard clip anti-aliased the same way.
#[inline]
pub fn hard(x: f32, last: &mut f32) -> f32 {
    let prev = std::mem::replace(last, x);
    let d = x - prev;
    let integral = |v: f32| {
        if v.abs() <= 1.0 {
            0.5 * v * v
        } else {
            v.abs() - 0.5
        }
    };
    if d.abs() < 1e-3 {
        (0.5 * (x + prev)).clamp(-1.0, 1.0)
    } else {
        (integral(x) - integral(prev)) / d
    }
}

/// `x` through `filters` in turn.
#[inline]
pub fn run(filters: &mut [Biquad], x: f32) -> f32 {
    filters.iter_mut().fold(x, |v, f| f.tick(v))
}

/// A level knob: silent at 0, unchanged at 5, +12 dB at 10.
pub fn level(k: f32) -> f32 {
    if k <= 0.0 {
        0.0
    } else {
        db_to_gain((k - 5.0) * if k < 5.0 { 6.0 } else { 2.4 })
    }
}

pub fn process(slot: &mut Slot, x: [f32; 2]) -> [f32; 2] {
    let k = slot.live;
    let mut out = [0.0f32; 2];
    if slot.id == 38 {
        return crush(slot, x);
    }
    for ch in 0..2 {
        let z = &mut slot.z[ch];
        let f = &mut slot.filters[ch];
        let dry = x[ch];
        out[ch] = match slot.id {
            1 => run(&mut f[..2], dry) * db_to_gain(2.4 * k[0]) * level(k[3]),
            2 => run(&mut f[..2], dry) * level(k[3]),
            3 => {
                let driven = soft(f[0].tick(dry) * db_to_gain(4.0 * k[0]), &mut z[0]);
                f[1].tick(driven * 0.6 + dry * 0.2) * level(k[3])
            }
            4 => {
                let pre = run(&mut f[..2], dry);
                let driven = soft(pre * db_to_gain(4.2 * k[0]) + 0.1, &mut z[0]) - 0.0997;
                f[2].tick(driven) * 0.6 * level(k[3])
            }
            5 => {
                let driven = soft(f[0].tick(dry) * db_to_gain(2.6 * k[0]), &mut z[0]);
                f[1].tick(driven) * 0.7 * level(k[3])
            }
            6 => {
                let pre = run(&mut f[..2], dry);
                let driven = hard(pre * db_to_gain(5.0 * k[0]), &mut z[0]);
                f[2].tick(driven) * 0.5 * level(k[3])
            }
            7 => {
                let first = soft(f[0].tick(dry) * db_to_gain(4.0 * k[0]), &mut z[0]);
                let second = hard(first * db_to_gain(2.0 * k[0]), &mut z[1]);
                run(&mut f[1..4], second) * 0.4 * level(k[3])
            }
            8 => {
                let bias = (k[2] - 5.0) * 0.12;
                let v = f[0].tick(dry) * db_to_gain(5.0 * k[0]) + bias;
                let driven = hard(v * 1.5, &mut z[0]) - (bias * 1.5).clamp(-1.0, 1.0);
                // The bias leaves a standing offset on a loud note: take it out.
                let dc = driven - z[1] + 0.995 * z[2];
                z[1] = driven;
                z[2] = dc;
                f[1].tick(dc) * 0.45 * level(k[3])
            }
            9 => {
                let driven = soft(f[0].tick(dry) * db_to_gain(4.0 * k[0]), &mut z[0]);
                // Rectifying doubles the frequency: the octave above.
                let up = driven.abs();
                let dc = up - z[1] + 0.995 * z[2];
                z[1] = up;
                z[2] = dc;
                let octave = k[1] / 10.0;
                f[1].tick(driven * (1.0 - octave) + dc * 2.0 * octave) * 0.5 * level(k[3])
            }
            _ => dry,
        };
    }
    out
}

fn crush(slot: &mut Slot, x: [f32; 2]) -> [f32; 2] {
    let k = slot.live;
    let steps = 2f32.powf(1.0 + k[0]);
    let hold = 1.0 + 3.0 * k[1];
    slot.count += 1.0;
    if slot.count >= hold {
        slot.count -= hold;
        for ch in 0..2 {
            slot.z[ch][0] = (x[ch].clamp(-1.0, 1.0) * steps).round() / steps;
        }
    }
    let mix = k[3] / 10.0;
    std::array::from_fn(|ch| x[ch] * (1.0 - mix) + slot.z[ch][0] * mix)
}

/// Dynamics, filter and pitch pedals.
pub fn others(slot: &mut Slot, x: [f32; 2], sr: f32) -> [f32; 2] {
    match slot.id {
        10..=14 => dynamics(slot, x, sr),
        15..=20 => super::filter::process(slot, x, sr),
        _ => super::filter::pitch(slot, x, sr),
    }
}

fn dynamics(slot: &mut Slot, x: [f32; 2], sr: f32) -> [f32; 2] {
    let k = slot.live;
    let peak = x[0].abs().max(x[1].abs());
    match slot.id {
        // Compressor and Sustainer: level the sound toward a target, more with Sustain.
        10 | 11 => {
            let attack = if slot.id == 10 { 1.0 + 6.0 * k[1] } else { 8.0 };
            let coeff = one_pole(if peak > slot.env { attack } else { 180.0 }, sr);
            slot.env += (peak - slot.env) * coeff;
            let threshold = -10.0 - 4.0 * k[0];
            let db = 20.0 * slot.env.max(1e-6).log10();
            let over = (db - threshold).max(0.0);
            let ratio = if slot.id == 10 { 4.0 } else { 12.0 };
            let gain = db_to_gain(-over * (1.0 - 1.0 / ratio) - threshold * 0.35);
            let blend = if slot.id == 10 { k[2] / 10.0 } else { 1.0 };
            let lvl = level(k[3]);
            std::array::from_fn(|ch| {
                let wet = x[ch] * gain;
                let wet = if slot.id == 11 {
                    slot.filters[ch][0].tick(wet)
                } else {
                    wet
                };
                (x[ch] * (1.0 - blend) + wet * blend) * lvl
            })
        }
        12 => {
            let coeff = one_pole(
                if peak > slot.env {
                    0.5
                } else {
                    30.0 + 60.0 * k[1]
                },
                sr,
            );
            slot.env += (peak - slot.env) * coeff;
            let threshold = db_to_gain(-70.0 + 5.0 * k[0]);
            let open = if slot.env > threshold {
                1.0
            } else {
                db_to_gain(-6.0 * k[2])
            };
            slot.z[0][0] += (open - slot.z[0][0]) * one_pole(2.0, sr);
            let gain = slot.z[0][0] * level(k[3]);
            [x[0] * gain, x[1] * gain]
        }
        13 => {
            let gain = (k[0] / 8.0).powi(2);
            [x[0] * gain, x[1] * gain]
        }
        _ => {
            let coeff = one_pole(
                if peak > slot.env {
                    0.1
                } else {
                    20.0 + 40.0 * k[1]
                },
                sr,
            );
            slot.env += (peak - slot.env) * coeff;
            let ceiling = db_to_gain(-24.0 + 2.4 * k[0]);
            let gain = (ceiling / slot.env.max(1e-6)).min(1.0);
            let lvl = level(k[3]);
            std::array::from_fn(|ch| (x[ch] * gain).clamp(-ceiling, ceiling) * lvl)
        }
    }
}
