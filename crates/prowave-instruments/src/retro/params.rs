//! Retro Synth settings: the engine choice, one section per engine, and the filter,
//! envelopes, LFO and global section they share.
use crate::param::{amount, choice, int, knob, log, params, ParamSpec};

pub const ENGINES: &[&str] = &["Analog", "Sync", "Wavetable", "FM"];
pub const FILTERS: &[&str] = &["Lowpass 24 dB", "Lowpass 12 dB", "Highpass", "Bandpass"];
pub const SHAPES: &[&str] = &["Sawtooth", "Square", "Triangle"];
pub const TABLES: &[&str] = &["Classic Morph", "Vocal", "Digital", "Additive"];

params! {
    ENGINE => choice("Engine", "Engine", ENGINES, 0),
    SHAPE1 => choice("Oscillator 1 Shape", "Analog Engine", SHAPES, 0),
    SHAPE2 => choice("Oscillator 2 Shape", "Analog Engine", SHAPES, 1),
    INTERVAL => int("Semitones", "Analog Engine", -24.0, 24.0, 0.0, "st"),
    DETUNE => knob("Detune", "Analog Engine", -50.0, 50.0, 8.0, "ct"),
    BALANCE => amount("Oscillator Mix", "Analog Engine", 0.5),
    PW => knob("Pulse Width", "Analog Engine", 0.05, 0.95, 0.5, ""),
    NOISE => amount("Noise", "Analog Engine", 0.0),
    SYNC_AMOUNT => amount("Sync Amount", "Sync Engine", 0.45),
    SYNC_ENV => amount("Envelope to Sync", "Sync Engine", 0.4),
    SYNC_SHAPE => choice("Oscillator 1 Shape", "Sync Engine", SHAPES, 0),
    TABLE => choice("Wavetable", "Wavetable Engine", TABLES, 0),
    POSITION => amount("Position", "Wavetable Engine", 0.25),
    POS_ENV => knob("Envelope to Position", "Wavetable Engine", -1.0, 1.0, 0.4, ""),
    WT_DETUNE => knob("Detune", "Wavetable Engine", -50.0, 50.0, 6.0, "ct"),
    RATIO => int("Harmonic", "FM Engine", 1.0, 16.0, 2.0, ""),
    FINE => knob("Fine Tune", "FM Engine", -50.0, 50.0, 0.0, "ct"),
    FM_AMOUNT => knob("FM Amount", "FM Engine", 0.0, 10.0, 2.0, ""),
    FM_ENV => knob("Envelope to FM", "FM Engine", -1.0, 1.0, 0.6, ""),
    FEEDBACK => amount("Feedback", "FM Engine", 0.0),
    FILTER => choice("Filter Type", "Filter", FILTERS, 0),
    CUTOFF => log("Cutoff", "Filter", 20.0, 20_000.0, 3_000.0, "Hz"),
    RESO => amount("Resonance", "Filter", 0.25),
    FILTER_ENV => knob("Envelope Amount", "Filter", -1.0, 1.0, 0.4, ""),
    KEY_TRACK => amount("Key Follow", "Filter", 0.3),
    F_ATTACK => log("Attack", "Filter Envelope", 0.001, 10.0, 0.01, "s"),
    F_DECAY => log("Decay", "Filter Envelope", 0.001, 10.0, 0.5, "s"),
    F_SUSTAIN => amount("Sustain", "Filter Envelope", 0.35),
    F_RELEASE => log("Release", "Filter Envelope", 0.001, 10.0, 0.3, "s"),
    A_ATTACK => log("Attack", "Amp Envelope", 0.001, 10.0, 0.005, "s"),
    A_DECAY => log("Decay", "Amp Envelope", 0.001, 10.0, 0.6, "s"),
    A_SUSTAIN => amount("Sustain", "Amp Envelope", 0.75),
    A_RELEASE => log("Release", "Amp Envelope", 0.001, 10.0, 0.3, "s"),
    LFO_RATE => log("Rate", "LFO", 0.05, 30.0, 5.0, "Hz"),
    VIBRATO => amount("Vibrato", "LFO", 0.0),
    LFO_FILTER => amount("Filter Modulation", "LFO", 0.0),
    LFO_SHAPE => amount("Shape Modulation", "LFO", 0.0),
    UNISON => int("Unison Voices", "Global", 1.0, 5.0, 1.0, ""),
    SPREAD => knob("Unison Detune", "Global", 0.0, 50.0, 12.0, "ct"),
    GLIDE => knob("Glide", "Global", 0.0, 2.0, 0.0, "s"),
    CHORUS => amount("Chorus", "Global", 0.2),
    VOLUME => knob("Volume", "Global", -40.0, 6.0, -6.0, "dB"),
}

pub fn specs() -> &'static [ParamSpec] {
    SPECS
}

/// The section of the engine `engine`.
pub fn engine_section(engine: usize) -> &'static str {
    [
        "Analog Engine",
        "Sync Engine",
        "Wavetable Engine",
        "FM Engine",
    ][engine.min(3)]
}
