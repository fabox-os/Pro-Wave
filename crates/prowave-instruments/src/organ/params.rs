//! Vintage B3 settings: nine drawbars, percussion, vibrato/chorus, drive and the Leslie.
use crate::param::{amount, choice, int, knob, params, toggle, ParamSpec};

pub const DRAWBARS: usize = 9;
pub const PERC_HARMONIC: &[&str] = &["Second", "Third"];
pub const PERC_DECAY: &[&str] = &["Fast", "Slow"];
pub const PERC_VOLUME: &[&str] = &["Normal", "Soft"];
pub const SCANNER: &[&str] = &["Off", "V1", "V2", "V3", "C1", "C2", "C3"];
pub const SPEEDS: &[&str] = &["Stop", "Chorale", "Tremolo"];

/// The footage of each drawbar.
pub const FOOTAGES: [&str; DRAWBARS] = [
    "16'", "5 1/3'", "8'", "4'", "2 2/3'", "2'", "1 3/5'", "1 1/3'", "1'",
];

const fn bar(default: f32) -> ParamSpec {
    int("Drawbars", "Drawbars", 0.0, 8.0, default, "")
}

params! {
    BAR1 => bar(8.0),
    BAR2 => bar(8.0),
    BAR3 => bar(8.0),
    BAR4 => bar(0.0),
    BAR5 => bar(0.0),
    BAR6 => bar(0.0),
    BAR7 => bar(0.0),
    BAR8 => bar(0.0),
    BAR9 => bar(0.0),
    PERC_ON => toggle("Percussion", "Percussion", true),
    PERC_HARM => choice("Harmonic", "Percussion", PERC_HARMONIC, 1),
    PERC_SPEED => choice("Decay", "Percussion", PERC_DECAY, 0),
    PERC_LEVEL => choice("Level", "Percussion", PERC_VOLUME, 0),
    CLICK => amount("Key Click", "Organ", 0.35),
    VIBRATO => choice("Vibrato / Chorus", "Organ", SCANNER, 6),
    DRIVE => amount("Distortion", "Organ", 0.15),
    VOLUME => knob("Volume", "Organ", -40.0, 6.0, -8.0, "dB"),
    ROTOR => choice("Rotor Speed", "Leslie", SPEEDS, 1),
    LESLIE_ON => toggle("Leslie", "Leslie", true),
    HORN_SLOW => knob("Horn Chorale", "Leslie", 0.2, 3.0, 0.83, "Hz"),
    HORN_FAST => knob("Horn Tremolo", "Leslie", 3.0, 10.0, 6.7, "Hz"),
    BASS_SLOW => knob("Rotor Chorale", "Leslie", 0.2, 3.0, 0.68, "Hz"),
    BASS_FAST => knob("Rotor Tremolo", "Leslie", 3.0, 10.0, 5.8, "Hz"),
    ACCEL => knob("Acceleration", "Leslie", 0.2, 3.0, 1.0, ""),
    SPREAD => amount("Stereo Width", "Leslie", 0.8),
}

pub fn specs() -> &'static [ParamSpec] {
    SPECS
}
