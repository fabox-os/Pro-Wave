//! Filter and pitch pedals.
// The channel (or line) number indexes several arrays at once.
#![allow(clippy::needless_range_loop)]

use super::drive::{level, run};
use super::slot::Slot;
use crate::dsp::{db_to_gain, one_pole, ratio_of, Biquad, Shape};
use std::f32::consts::TAU;

/// The three formants (Hz) of five vowels, a e i o u.
const VOWELS: [[f32; 3]; 5] = [
    [730.0, 1_090.0, 2_440.0],
    [530.0, 1_840.0, 2_480.0],
    [270.0, 2_290.0, 3_010.0],
    [570.0, 840.0, 2_410.0],
    [300.0, 870.0, 2_240.0],
];

/// How often the moving filters are recomputed, in samples.
const UPDATE: f32 = 16.0;

/// A swept filter: its coefficients are recomputed every [`UPDATE`] samples.
fn due(slot: &mut Slot) -> bool {
    slot.count -= 1.0;
    if slot.count <= 0.0 {
        slot.count = UPDATE;
        true
    } else {
        false
    }
}

fn set(slot: &mut Slot, band: usize, shape: Shape, hz: f32, q: f32, sr: f32) {
    let n = Biquad::make(shape, hz, q, 0.0, sr);
    for ch in slot.filters.iter_mut() {
        ch[band] = ch[band].retuned(n);
    }
}

pub fn process(slot: &mut Slot, x: [f32; 2], sr: f32) -> [f32; 2] {
    let k = slot.live;
    let peak = x[0].abs().max(x[1].abs());
    match slot.id {
        15 => {
            let lvl = level(k[3]) * 2.0;
            std::array::from_fn(|ch| slot.filters[ch][0].tick(x[ch]) * lvl * (1.0 + k[1] * 0.15))
        }
        16 | 17 => {
            let coeff = one_pole(if peak > slot.env { 5.0 } else { 120.0 }, sr);
            slot.env += (peak - slot.env) * coeff;
            if due(slot) {
                let amount = (slot.env * db_to_gain(3.0 * k[0])).min(1.0);
                if slot.id == 16 {
                    let range = 0.3 + 0.27 * k[2];
                    let sweep = if k[3] >= 5.0 { 1.0 - amount } else { amount };
                    let hz = 300.0 * 2f32.powf(sweep * range);
                    set(slot, 0, Shape::Band, hz, 1.0 + k[1], sr);
                } else {
                    let base = 80.0 * 2f32.powf(k[2] * 0.6);
                    let hz = (base * 2f32.powf(amount * 4.0)).min(12_000.0);
                    set(slot, 0, Shape::Low, hz, 0.7 + k[1] * 0.9, sr);
                }
            }
            if slot.id == 16 {
                std::array::from_fn(|ch| slot.filters[ch][0].tick(x[ch]) * (2.0 + k[1] * 0.2))
            } else {
                let mix = k[3] / 10.0;
                std::array::from_fn(|ch| {
                    x[ch] * (1.0 - mix) + slot.filters[ch][0].tick(x[ch]) * mix * 0.8
                })
            }
        }
        20 => {
            slot.phase += (0.05 + 0.3 * k[1]) / sr;
            slot.phase -= slot.phase.floor();
            if due(slot) {
                let pos =
                    (k[0] / 10.0 * 4.0 + (slot.phase * TAU).sin() * k[2] * 0.2).clamp(0.0, 4.0);
                let i = (pos as usize).min(3);
                let t = pos - i as f32;
                for band in 0..3 {
                    let hz = VOWELS[i][band] + (VOWELS[i + 1][band] - VOWELS[i][band]) * t;
                    set(slot, band, Shape::Band, hz, 9.0, sr);
                }
            }
            let mix = k[3] / 10.0;
            std::array::from_fn(|ch| {
                let f = &mut slot.filters[ch];
                let wet = f[0].tick(x[ch]) * 3.0 + f[1].tick(x[ch]) * 2.0 + f[2].tick(x[ch]);
                x[ch] * (1.0 - mix) + wet * mix
            })
        }
        18 => std::array::from_fn(|ch| run(&mut slot.filters[ch], x[ch])),
        _ => {
            let lvl = level(k[3]);
            std::array::from_fn(|ch| run(&mut slot.filters[ch][..2], x[ch]) * lvl)
        }
    }
}

/// Octaver, Pitch Shifter and Harmonizer.
pub fn pitch(slot: &mut Slot, x: [f32; 2], sr: f32) -> [f32; 2] {
    let k = slot.live;
    let window = 0.045 * sr;
    let base = 0.025 * sr;
    // Knob to semitones: 0..10 is one octave down to one octave up.
    let semis = |v: f32| ((v - 5.0) * 2.4).round();
    std::array::from_fn(|ch| {
        slot.lines[ch].push(x[ch]);
        let mut voice = |i: usize, semitones: f32| {
            slot.shift[ch][i].read(&slot.lines[ch], base, ratio_of(semitones), window)
        };
        match slot.id {
            29 => {
                let one = voice(0, -12.0) * k[0] / 10.0;
                let two = voice(1, -24.0) * k[1] / 10.0;
                let low = slot.filters[ch][0].tick(one);
                let lower = slot.filters[ch][1].tick(two);
                x[ch] * k[3] / 10.0 + low + lower
            }
            30 => {
                let wet = voice(0, semis(k[0]) + (k[1] - 5.0) * 0.1);
                let wet = slot.filters[ch][0].tick(wet);
                let mix = k[3] / 10.0;
                x[ch] * (1.0 - mix) + wet * mix
            }
            31 => {
                let wet = voice(0, semis(k[0])) + voice(1, semis(k[1]));
                let wet = slot.filters[ch][0].tick(wet * 0.7);
                let mix = k[3] / 10.0;
                x[ch] * (1.0 - mix * 0.5) + wet * mix
            }
            _ => x[ch],
        }
    })
}
