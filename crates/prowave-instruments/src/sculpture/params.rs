//! Sculpture settings: the exciting object, the disturbing object, the string's material,
//! the pickups and the body.
use crate::param::{amount, choice, hidden, int, knob, log, params, ParamSpec};

pub const EXCITERS: &[&str] = &["Pick", "Strike", "Bow", "Blow"];
pub const DISTURBERS: &[&str] = &["Off", "Damper", "Obstacle"];

params! {
    EXCITER => choice("Type", "Object 1", EXCITERS, 0),
    EXCITE_POS => knob("Position", "Object 1", 0.02, 0.5, 0.13, ""),
    STRENGTH => amount("Strength", "Object 1", 0.7),
    HARDNESS => amount("Hardness", "Object 1", 0.6),
    VELOCITY => amount("Velocity Sensitivity", "Object 1", 0.7),
    DISTURBER => choice("Type", "Object 2", DISTURBERS, 0),
    DISTURB_POS => knob("Position", "Object 2", 0.02, 0.5, 0.33, ""),
    DISTURB_AMOUNT => amount("Strength", "Object 2", 0.5),
    MATERIAL_X => hidden(0.0, 1.0, 0.0),
    MATERIAL_Y => hidden(0.0, 1.0, 0.0),
    MEDIA_LOSS => amount("Media Loss", "Material", 0.1),
    TENSION => amount("Tension Modulation", "Material", 0.15),
    RESOLUTION => int("Resolution", "Material", 8.0, 64.0, 40.0, ""),
    PICKUP_A => knob("Pickup A", "Pickups", 0.02, 0.5, 0.11, ""),
    PICKUP_B => knob("Pickup B", "Pickups", 0.02, 0.5, 0.37, ""),
    SPREAD => amount("Stereo Width", "Pickups", 0.5),
    BODY_LOW => knob("Low", "Body", -12.0, 12.0, 0.0, "dB"),
    BODY_MID => knob("Mid", "Body", -12.0, 12.0, 2.0, "dB"),
    BODY_HIGH => knob("High", "Body", -12.0, 12.0, 0.0, "dB"),
    DRIVE => amount("Distortion", "Body", 0.0),
    RELEASE => log("Release", "Output", 0.02, 10.0, 0.3, "s"),
    VIB_RATE => log("Vibrato Rate", "Output", 0.5, 12.0, 5.0, "Hz"),
    VIB_DEPTH => amount("Vibrato", "Output", 0.0),
    VOLUME => knob("Volume", "Output", -40.0, 6.0, -6.0, "dB"),
}

pub fn specs() -> &'static [ParamSpec] {
    SPECS
}

/// The material pad's corners: ring time of the fundamental in seconds, how much faster the
/// upper partials die, and the stiffness that stretches them.
/// Nylon (0, 0), Steel (1, 0), Wood (0, 1), Glass (1, 1).
pub const MATERIALS: [(&str, f32, f32, f32); 4] = [
    ("Nylon", 3.0, 0.55, 0.000_02),
    ("Steel", 9.0, 0.08, 0.000_15),
    ("Wood", 0.7, 1.4, 0.000_8),
    ("Glass", 5.0, 0.04, 0.003),
];

/// Ring time, upper loss and stiffness at (`x`, `y`) of the pad.
pub fn material(x: f32, y: f32) -> (f32, f32, f32) {
    let w = [(1.0 - x) * (1.0 - y), x * (1.0 - y), (1.0 - x) * y, x * y];
    let mix = |f: fn(&(&str, f32, f32, f32)) -> f32| {
        MATERIALS
            .iter()
            .zip(w)
            .map(|(m, w)| f(m).ln() * w)
            .sum::<f32>()
            .exp()
    };
    (mix(|m| m.1), mix(|m| m.2), mix(|m| m.3))
}
