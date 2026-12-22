//! Alchemy's settings: two sources, the filter, envelopes, the morph pad with its four
//! corners, the multi-stage envelope (MSEG), an LFO and the arpeggiator.
use crate::param::{amount, choice, hidden, int, knob, log, params, toggle, ParamSpec};
use std::sync::OnceLock;

pub const WAVES: &[&str] = &["Sawtooth", "Square", "Triangle", "Sine"];
pub const B_MODES: &[&str] = &["Sampler", "Granular"];
pub const FILTERS: &[&str] = &["Lowpass", "Highpass", "Bandpass"];
pub const TARGETS: &[&str] = &[
    "Off",
    "Cutoff",
    "Pitch",
    "Volume",
    "Morph X",
    "Morph Y",
    "Grain Position",
];
pub const ARP_MODES: &[&str] = &["Up", "Down", "Up/Down", "Random", "As Played"];
pub const ARP_RATES: &[&str] = &["1/4", "1/8", "1/8T", "1/16", "1/16T", "1/32"];
/// Beats of each arpeggiator rate.
pub const ARP_BEATS: [f64; 6] = [1.0, 0.5, 1.0 / 3.0, 0.25, 1.0 / 6.0, 0.125];

/// Points of the multi-stage envelope.
pub const MSEG_POINTS: usize = 8;
/// Corners of the morph pad: (0,0), (1,0), (0,1), (1,1).
pub const CORNERS: usize = 4;
/// Source B level (A is 1 minus it), cutoff, resonance, grain position, detune.
pub const CORNER_FIELDS: usize = 5;

params! {
    WAVE => choice("Waveform", "Source A", WAVES, 0),
    A_SEMI => int("Semitones", "Source A", -24.0, 24.0, 0.0, "st"),
    UNISON => int("Unison Voices", "Source A", 1.0, 7.0, 3.0, ""),
    A_DETUNE => knob("Unison Detune", "Source A", 0.0, 50.0, 12.0, "ct"),
    A_LEVEL => amount("Level", "Source A", 0.8),
    B_MODE => choice("Mode", "Source B", B_MODES, 0),
    B_SEMI => int("Semitones", "Source B", -24.0, 24.0, 0.0, "st"),
    B_START => amount("Position", "Source B", 0.0),
    B_LOOP => toggle("Loop", "Source B", true),
    B_LEVEL => amount("Level", "Source B", 0.8),
    GRAIN_MS => log("Grain Size", "Granular", 10.0, 500.0, 90.0, "ms"),
    DENSITY => log("Density", "Granular", 2.0, 100.0, 25.0, "Hz"),
    SPRAY => amount("Spray", "Granular", 0.05),
    GRAIN_PITCH => knob("Pitch Spread", "Granular", 0.0, 100.0, 5.0, "ct"),
    MIX => amount("Source Mix", "Morph", 0.5),
    FILTER => choice("Filter Type", "Filter", FILTERS, 0),
    CUTOFF => log("Cutoff", "Filter", 20.0, 20_000.0, 6_000.0, "Hz"),
    RESO => amount("Resonance", "Filter", 0.2),
    FILTER_ENV => knob("Envelope Amount", "Filter", -1.0, 1.0, 0.2, ""),
    ATTACK => log("Attack", "Amp Envelope", 0.001, 10.0, 0.02, "s"),
    DECAY => log("Decay", "Amp Envelope", 0.001, 10.0, 0.8, "s"),
    SUSTAIN => amount("Sustain", "Amp Envelope", 0.8),
    RELEASE => log("Release", "Amp Envelope", 0.001, 10.0, 0.5, "s"),
    MSEG_TARGET => choice("Destination", "MSEG", TARGETS, 1),
    MSEG_DEPTH => knob("Amount", "MSEG", -1.0, 1.0, 0.3, ""),
    MSEG_LOOP => toggle("Loop", "MSEG", false),
    MSEG_SUSTAIN => int("Sustain Point", "MSEG", 1.0, 8.0, 4.0, ""),
    LFO_RATE => log("Rate", "LFO", 0.05, 20.0, 3.0, "Hz"),
    LFO_TARGET => choice("Destination", "LFO", TARGETS, 0),
    LFO_DEPTH => knob("Amount", "LFO", -1.0, 1.0, 0.2, ""),
    MORPH_ON => toggle("Morph", "Morph", false),
    MORPH_X => hidden(0.0, 1.0, 0.0),
    MORPH_Y => hidden(0.0, 1.0, 0.0),
    ARP_ON => toggle("Arpeggiator", "Arpeggiator", false),
    ARP_MODE => choice("Mode", "Arpeggiator", ARP_MODES, 0),
    ARP_RATE => choice("Rate", "Arpeggiator", ARP_RATES, 3),
    ARP_OCTAVES => int("Octaves", "Arpeggiator", 1.0, 4.0, 1.0, ""),
    ARP_GATE => knob("Gate", "Arpeggiator", 0.05, 1.0, 0.6, ""),
    VOLUME => knob("Volume", "Output", -40.0, 6.0, -8.0, "dB"),
}

/// Index of the first MSEG point: time from the point before (s), level (0 to 1).
pub const MSEG_FIRST: usize = VOLUME + 1;
/// Index of the first morph corner.
pub const CORNER_FIRST: usize = MSEG_FIRST + MSEG_POINTS * 2;

pub fn specs() -> &'static [ParamSpec] {
    static ALL: OnceLock<Vec<ParamSpec>> = OnceLock::new();
    ALL.get_or_init(|| {
        let mut all = SPECS.to_vec();
        const POINTS: [(f32, f32); MSEG_POINTS] = [
            (0.0, 0.0),
            (0.05, 1.0),
            (0.4, 0.4),
            (0.4, 0.6),
            (0.8, 0.0),
            (0.2, 0.0),
            (0.2, 0.0),
            (0.2, 0.0),
        ];
        for (time, level) in POINTS {
            all.push(hidden(0.0, 10.0, time));
            all.push(hidden(0.0, 1.0, level));
        }
        const CORNER: [[f32; CORNER_FIELDS]; CORNERS] = [
            [0.0, 8_000.0, 0.1, 0.0, 8.0],
            [1.0, 12_000.0, 0.1, 0.3, 4.0],
            [0.3, 600.0, 0.5, 0.6, 25.0],
            [0.7, 2_000.0, 0.7, 0.85, 12.0],
        ];
        for corner in CORNER {
            all.push(hidden(0.0, 1.0, corner[0]));
            all.push(hidden(20.0, 20_000.0, corner[1]));
            all.push(hidden(0.0, 1.0, corner[2]));
            all.push(hidden(0.0, 1.0, corner[3]));
            all.push(hidden(0.0, 50.0, corner[4]));
        }
        all
    })
}
