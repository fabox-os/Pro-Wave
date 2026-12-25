//! Delay and reverb pedals.
use super::drive::run;
use super::slot::{Slot, MAX_DELAY};
use std::f32::consts::TAU;

/// The delay time of a Time knob in seconds, 20 ms to [`MAX_DELAY`].
fn seconds(k: f32) -> f32 {
    0.02 * (MAX_DELAY * 0.97 / 0.02).powf(k / 10.0)
}

pub fn process(slot: &mut Slot, x: [f32; 2], sr: f32) -> [f32; 2] {
    if slot.id >= 36 {
        return reverb(slot, x, sr);
    }
    let k = slot.live;
    let repeat = k[1] * 0.092;
    let mix = k[3] / 10.0;
    // The time glides when the knob turns, as a tape or a bucket chain does.
    let target = seconds(k[0]) * sr;
    if slot.env <= 0.0 {
        slot.env = target;
    }
    slot.env += (target - slot.env) * 0.000_5;
    let mut delay = slot.env;
    if slot.id == 34 {
        slot.phase += 0.9 / sr;
        slot.phase -= slot.phase.floor();
        delay += (slot.phase * TAU).sin() * k[2] * 0.000_25 * sr;
    }
    let heard: [f32; 2] = std::array::from_fn(|ch| slot.lines[ch].read(delay));
    let mut send = [0.0f32; 2];
    for ch in 0..2 {
        let mut back = heard[ch];
        if slot.id != 33 {
            back = run(&mut slot.filters[ch][..2], back);
        }
        if slot.id == 32 || slot.id == 34 {
            // Bucket chains and tape saturate.
            back = (back * 1.2).tanh() / 1.2;
        }
        send[ch] = back * repeat;
    }
    if slot.id == 35 {
        // Ping-pong: the input goes left, each echo crosses to the other side.
        slot.lines[0].push(0.5 * (x[0] + x[1]) + send[1]);
        slot.lines[1].push(send[0]);
    } else {
        for ch in 0..2 {
            slot.lines[ch].push(x[ch] + send[ch]);
        }
    }
    std::array::from_fn(|ch| x[ch] * (1.0 - mix * 0.3) + heard[ch] * mix)
}

/// Comb lengths in ms: a spring is short and uneven, a plate dense.
const SPRING: [f32; 6] = [29.7, 37.1, 41.9, 43.7, 33.3, 47.9];
const PLATE: [f32; 6] = [17.3, 22.9, 29.1, 31.7, 37.9, 41.3];

/// Six damped combs in parallel, then, for the spring, a chain of dispersive all-passes.
fn reverb(slot: &mut Slot, x: [f32; 2], sr: f32) -> [f32; 2] {
    let k = slot.live;
    let spring = slot.id == 36;
    let size = if spring { 1.0 } else { 0.6 + 0.08 * k[2] };
    let decay = 0.3 + 0.55 * k[0];
    let mix = k[3] / 10.0;
    let mono = 0.5 * (x[0] + x[1]);
    let mut wet = [0.0f32; 2];
    let mut input = slot.filters[0][1].tick(mono);
    if spring {
        // The boing: many small all-passes delay the highs against the lows.
        let a = 0.3 + 0.05 * k[2];
        for z in slot.z[0].iter_mut() {
            let y = -a * input + *z;
            *z = input + a * y;
            input = y;
        }
    }
    let times = if spring { &SPRING } else { &PLATE };
    for (i, (comb, ms)) in slot.combs.iter_mut().zip(times).enumerate() {
        let d = ms * size * 0.001 * sr;
        let out = comb.read(d);
        // RT60 gives each comb the same decay time.
        let gain = 0.001f32.powf(d / sr / decay);
        let damp = &mut slot.z[1][i];
        *damp += (out - *damp) * 0.6;
        comb.push(input + *damp * gain);
        wet[i % 2] += out;
        wet[1 - i % 2] += out * 0.3;
    }
    std::array::from_fn(|ch| {
        let w = slot.filters[ch][0].tick(wet[ch] * 0.22);
        x[ch] * (1.0 - mix * 0.4) + w * mix
    })
}
