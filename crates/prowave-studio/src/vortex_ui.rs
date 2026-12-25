//! What the Vortex Pulse pedal is made of in any interface, on the 544 x 864 grid of its
//! design: the four knobs, the VCA selector's place and the lamp.

use prowave_engine::vortex_pulse::{idx, METER_FULL_DB};

/// A knob of the panel: its parameter, label, where it sits and its two end labels.
pub struct Knob {
    pub param: usize,
    pub label: &'static str,
    pub x: f32,
    pub ends: (&'static str, &'static str),
}

const fn knob(
    param: usize,
    label: &'static str,
    x: f32,
    ends: (&'static str, &'static str),
) -> Knob {
    Knob {
        param,
        label,
        x,
        ends,
    }
}

pub const KNOBS: [Knob; 4] = [
    knob(idx::LEVEL, "LEVEL", 92.0, ("MIN", "MAX")),
    knob(idx::TONE, "TONE", 212.0, ("LO", "HI")),
    knob(idx::ATTACK, "ATTACK", 330.0, ("MIN", "MAX")),
    knob(idx::SUSTAIN, "SUSTAIN", 450.0, ("MIN", "MAX")),
];
pub const KNOB_Y: f32 = 225.0;
pub const SWITCH_Y: f32 = 362.0;

/// How many of the lamp's nine segments are lit: one shows the pedal is on, and the rest grow
/// with the gain reduction.
pub fn lamp(on: bool, reduction: f32) -> usize {
    if on {
        1 + ((reduction.clamp(0.0, METER_FULL_DB) / METER_FULL_DB) * 8.0).ceil() as usize
    } else {
        0
    }
}
