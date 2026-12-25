//! What the Hornet Compressor's faceplate is made of in any interface, on the 1024 x 725 grid
//! of its design: the seven dials and how they turn, their three groups and the gain reduction
//! meter.

use prowave_engine::hornet::{idx, THRESHOLD_DB};
use prowave_engine::ParamInfo;

/// A dial of the faceplate: its parameter, its label and where it sits.
pub struct Dial {
    pub param: usize,
    pub label: &'static str,
    pub x: f32,
}

const fn dial(param: usize, label: &'static str, x: f32) -> Dial {
    Dial { param, label, x }
}

pub const DIALS: [Dial; 7] = [
    dial(idx::INPUT, "INPUT", 96.0),
    dial(idx::MIX, "MIX", 214.0),
    dial(idx::ATTACK, "ATTACK", 358.0),
    dial(idx::RELEASE, "RELEASE", 497.0),
    dial(idx::RATIO, "RATIO", 636.0),
    dial(idx::OUTPUT, "OUTPUT", 808.0),
    dial(idx::LINK, "STEREO LINK", 927.0),
];
pub const DIAL_Y: f32 = 572.0;

/// The three groups: title, body span, and the span of the tab that carries the title.
pub const GROUPS: [(&str, f32, f32, f32, f32); 3] = [
    ("INPUT & DRIVE", 28.0, 283.0, 48.0, 262.0),
    ("DYNAMICS & TIMING", 305.0, 718.0, 392.0, 630.0),
    ("OUTPUT & STEREO", 740.0, 996.0, 760.0, 975.0),
];

/// How a dial turns.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Turn {
    Smooth,
    /// Whole numbers: Ratio's five settings.
    Steps,
    /// Off or on: Stereo Link.
    Switch,
}

pub fn turn_of(param: usize) -> Turn {
    match param {
        idx::RATIO => Turn::Steps,
        idx::LINK => Turn::Switch,
        _ => Turn::Smooth,
    }
}

/// How far a dial turns (of its whole range) for each point the pointer moves; Shift is the
/// fine setting.
pub fn sensitivity(turn: Turn, fine: bool) -> f32 {
    let normal = match turn {
        Turn::Smooth => 0.006,
        Turn::Steps => 0.012,
        Turn::Switch => 0.02,
    };
    if fine {
        normal * 0.2
    } else {
        normal
    }
}

/// The value a gesture lands on: whole numbers for Ratio, 0 or 1 for Stereo Link.
pub fn settle(turn: Turn, info: &ParamInfo, v: f32) -> f32 {
    match turn {
        Turn::Smooth => v,
        Turn::Steps => v.round().clamp(info.min, info.max),
        Turn::Switch => {
            if v >= 0.5 {
                1.0
            } else {
                0.0
            }
        }
    }
}

/// Where the pointer of a dial at `value` stands, 0 to 1. A stepped dial rests in the middle of
/// its step, so its first setting already shows a little of the arc.
pub fn dial_norm(turn: Turn, info: &ParamInfo, value: f32) -> f32 {
    match turn {
        Turn::Steps => {
            (value.round().clamp(info.min, info.max) - info.min + 0.5) / (info.max - info.min + 1.0)
        }
        _ => info.to_norm(value),
    }
}

/// The threshold in dB: it does not move; Input moves the sound towards it.
pub fn threshold(input: f32) -> f32 {
    THRESHOLD_DB - input
}

/// The segments of the gain reduction meter.
pub const SEGMENTS: usize = 18;

/// What the meter shows for a reduction of `reduction` dB: the dB, 24 at most, and how many
/// segments are lit.
pub fn metered(reduction: f32) -> (f32, usize) {
    let gr = reduction.clamp(0.0, 24.0);
    (gr, ((gr / 24.0) * SEGMENTS as f32).ceil() as usize)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests;
