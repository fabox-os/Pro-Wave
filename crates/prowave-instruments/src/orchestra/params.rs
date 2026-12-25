//! Studio Strings and Studio Horns settings: the section and ensemble, and the articulation
//! set (switching mode, current articulation, and each one's key, channel and velocity).
use super::articulation::SWITCHING;
use super::Family;
use crate::param::{amount, choice, hidden, int, knob, log, ParamSpec};
use std::sync::OnceLock;

pub const STRING_SECTIONS: &[&str] = &["All Strings", "Violins", "Violas", "Cellos", "Basses"];
pub const HORN_SECTIONS: &[&str] = &[
    "All Horns",
    "Trumpets",
    "French Horns",
    "Trombones",
    "Tubas",
];
pub const STRING_ARTICULATIONS: &[&str] = &[
    "Sustain",
    "Legato",
    "Staccato",
    "Spiccato",
    "Pizzicato",
    "Tremolo",
    "Marcato",
];
pub const HORN_ARTICULATIONS: &[&str] = &[
    "Sustain",
    "Legato",
    "Staccato",
    "Marcato",
    "Sforzando",
    "Muted",
    "Fall",
];
/// Where the key switches start: C0 (MIDI note 24).
pub const FIRST_SWITCH: u8 = 24;

pub const SECTION: usize = 0;
pub const PLAYERS: usize = 1;
pub const DETUNE: usize = 2;
pub const VIB_RATE: usize = 3;
pub const VIB_DEPTH: usize = 4;
pub const BRIGHTNESS: usize = 5;
pub const ATTACK: usize = 6;
pub const RELEASE: usize = 7;
pub const EXPRESSION: usize = 8;
pub const VOLUME: usize = 9;
pub const SWITCH_MODE: usize = 10;
pub const ARTICULATION: usize = 11;
/// Index of the triggers of the first articulation: key, channel, lowest velocity.
pub const TRIGGER_FIRST: usize = 12;
pub const TRIGGER_FIELDS: usize = 3;

pub fn articulations(family: Family) -> &'static [&'static str] {
    match family {
        Family::Strings => STRING_ARTICULATIONS,
        Family::Horns => HORN_ARTICULATIONS,
    }
}

fn build(family: Family) -> Vec<ParamSpec> {
    let names = articulations(family);
    let horns = family == Family::Horns;
    let sections = if horns {
        HORN_SECTIONS
    } else {
        STRING_SECTIONS
    };
    const E: &str = "Ensemble";
    let mut all = vec![
        choice("Section", E, sections, 0),
        int("Players", E, 1.0, 8.0, if horns { 3.0 } else { 6.0 }, ""),
        knob("Unison Detune", E, 0.0, 40.0, 9.0, "ct"),
        log("Vibrato Rate", "Expression", 2.0, 10.0, 5.6, "Hz"),
        amount("Vibrato", "Expression", if horns { 0.15 } else { 0.45 }),
        amount("Brightness", "Expression", 0.55),
        log(
            "Attack",
            "Expression",
            0.01,
            2.0,
            if horns { 0.07 } else { 0.18 },
            "s",
        ),
        log("Release", "Expression", 0.02, 4.0, 0.35, "s"),
        amount("Expression", "Expression", 1.0),
        knob("Volume", "Expression", -40.0, 6.0, -8.0, "dB"),
        choice("Switching", "Articulation", SWITCHING, 0),
        choice("Articulation", "Articulation", names, 0),
    ];
    let span = 126 / names.len();
    for i in 0..names.len() {
        all.push(hidden(0.0, 127.0, f32::from(FIRST_SWITCH) + i as f32));
        all.push(hidden(1.0, 16.0, i as f32 + 1.0));
        all.push(hidden(1.0, 127.0, (1 + i * span) as f32));
    }
    all
}

pub fn specs(family: Family) -> &'static [ParamSpec] {
    static STRINGS: OnceLock<Vec<ParamSpec>> = OnceLock::new();
    static HORNS: OnceLock<Vec<ParamSpec>> = OnceLock::new();
    match family {
        Family::Strings => STRINGS.get_or_init(|| build(Family::Strings)),
        Family::Horns => HORNS.get_or_init(|| build(Family::Horns)),
    }
}
