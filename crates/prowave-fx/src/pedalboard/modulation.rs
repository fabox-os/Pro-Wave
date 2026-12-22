//! Modulation pedals.
use super::drive::level;
use super::slot::Slot;
use std::f32::consts::{PI, TAU};

/// One first-order all-pass with coefficient `a`, its memory in `z`.
#[inline]
fn all_pass(x: f32, a: f32, z: &mut f32) -> f32 {
    let y = -a * x + *z;
    *z = x + a * y;
    y
}

/// The LFO's speed in Hz for a Rate knob.
fn rate(k: f32) -> f32 {
    0.08 * 2f32.powf(k * 0.7)
}

pub fn process(slot: &mut Slot, x: [f32; 2], sr: f32) -> [f32; 2] {
    let k = slot.live;
    let hz = match slot.id {
        26 => 0.6 + 0.65 * k[0],
        28 => 0.0,
        _ => rate(k[0]),
    };
    slot.phase += hz / sr;
    slot.phase -= slot.phase.floor();
    let phase = slot.phase;
    let lfo = |offset: f32| ((phase + offset) * TAU).sin();
    match slot.id {
        21 => {
            let mix = k[3] / 10.0;
            std::array::from_fn(|ch| {
                slot.lines[ch].push(x[ch]);
                let ms = 4.0 + 1.6 * k[2] + (1.0 + lfo(0.25 * ch as f32)) * 0.35 * k[1];
                let wet = slot.lines[ch].read(ms * 0.001 * sr);
                x[ch] * (1.0 - mix * 0.5) + wet * mix * 0.8
            })
        }
        22 => {
            let mix = k[3] / 10.0;
            std::array::from_fn(|ch| {
                let ms = 0.6 + (1.0 + lfo(0.25 * ch as f32)) * 0.3 * k[1];
                let wet = slot.lines[ch].read(ms * 0.001 * sr);
                slot.lines[ch].push(x[ch] + wet * k[2] * 0.09);
                x[ch] * (1.0 - mix * 0.5) + wet * mix * 0.7
            })
        }
        23 | 27 => {
            let mix = k[3] / 10.0;
            std::array::from_fn(|ch| {
                let m = 0.5 + 0.5 * lfo(0.1 * ch as f32);
                let z = &mut slot.z[ch];
                let feedback = if slot.id == 23 { k[2] * 0.085 } else { 0.0 };
                let mut s = x[ch] + z[7] * feedback;
                for (stage, mem) in z.iter_mut().take(4).enumerate() {
                    // The Vibe's four stages sit apart, as its capacitors did; the Phaser's
                    // move together.
                    let spread = if slot.id == 27 {
                        [0.4, 1.0, 2.6, 7.0][stage] * (0.5 + 0.1 * k[2])
                    } else {
                        1.0
                    };
                    let f = 180.0 * spread * 2f32.powf(m * k[1] * 0.45);
                    let t = (PI * f.min(sr * 0.45) / sr).tan();
                    s = all_pass(s, (1.0 - t) / (1.0 + t), mem);
                }
                z[7] = s;
                x[ch] * (1.0 - mix * 0.5) + s * mix * 0.5
            })
        }
        24 => {
            let lvl = level(k[3]);
            std::array::from_fn(|ch| {
                slot.lines[ch].push(x[ch]);
                let ms = 4.0 + lfo(0.0) * 0.25 * k[1];
                slot.lines[ch].read(ms * 0.001 * sr) * lvl
            })
        }
        25 => {
            let depth = k[1] / 10.0;
            // Shape runs from a sine to nearly a square.
            let sharp = 1.0 + 1.2 * k[2];
            let wave = (lfo(0.0) * sharp).clamp(-1.0, 1.0);
            let gain = (1.0 - depth * (0.5 - 0.5 * wave)) * level(k[3]);
            [x[0] * gain, x[1] * gain]
        }
        26 => {
            let mix = k[3] / 10.0;
            let balance = k[2] / 10.0;
            let depth = k[1] / 10.0;
            let drum = [(phase * TAU * 0.85).sin(), (phase * TAU * 0.85).cos()];
            let mono = 0.5 * (x[0] + x[1]);
            let low = slot.filters[0][0].tick(mono);
            let high = slot.filters[0][1].tick(mono);
            slot.lines[0].push(high);
            slot.lines[1].push(low);
            std::array::from_fn(|ch| {
                let turn = 0.25 * ch as f32;
                let horn = slot.lines[0].read((1.0 + lfo(turn) * 0.6 * depth) * 0.001 * sr)
                    * (1.0 + 0.4 * depth * lfo(turn + 0.25));
                let bass = slot.lines[1].read(0.001 * sr) * (1.0 + 0.3 * depth * drum[ch]);
                let wet = horn * balance * 2.0 + bass * (1.0 - balance) * 2.0;
                x[ch] * (1.0 - mix) + wet * mix
            })
        }
        28 => {
            let f = 20.0 * 2f32.powf(k[0] * 0.7) * 2f32.powf((k[1] - 5.0) / 60.0);
            slot.env += f / sr;
            slot.env -= slot.env.floor();
            let carrier = (slot.env * TAU).sin();
            let mix = k[3] / 10.0;
            std::array::from_fn(|ch| x[ch] * (1.0 - mix) + x[ch] * carrier * mix)
        }
        _ => x,
    }
}
