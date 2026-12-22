//! ES2's settings: three oscillators, two filters, distortion, envelopes, LFOs, the vector
//! envelope and the ten router slots.
use crate::param::{amount, choice, hidden, int, knob, log, params, toggle, ParamSpec};
use std::sync::OnceLock;

pub const WAVES: &[&str] = &["Sawtooth", "Pulse", "Sine", "Triangle"];
pub const FILTER_MODES: &[&str] = &["Lowpass", "Highpass", "Bandpass", "Band Reject", "Peak"];
pub const SLOPES: &[&str] = &["12 dB", "24 dB"];
pub const ROUTING: &[&str] = &["Serial", "Parallel"];
pub const DIST_TYPES: &[&str] = &["Off", "Soft", "Hard"];
pub const VOICE_MODES: &[&str] = &["Poly", "Mono", "Legato"];
pub const LFO_WAVES: &[&str] = &["Sine", "Triangle", "Sawtooth", "Square", "Random"];

/// What can modulate.
pub const SOURCES: &[&str] = &[
    "Off",
    "LFO 1",
    "LFO 2",
    "Envelope 1",
    "Envelope 2",
    "Envelope 3",
    "Velocity",
    "Key Follow",
    "Mod Wheel",
    "Pitch Bend",
    "Pad X",
    "Pad Y",
    "Aftertouch",
    "Constant",
];
/// What can be modulated.
pub const DESTINATIONS: &[&str] = &[
    "Off",
    "Pitch 1",
    "Pitch 2",
    "Pitch 3",
    "All Pitches",
    "Pulse Width 1",
    "Pulse Width 2",
    "Pulse Width 3",
    "FM Amount",
    "Level 1",
    "Level 2",
    "Level 3",
    "Cutoff 1",
    "Resonance 1",
    "Cutoff 2",
    "Distortion",
    "Volume",
    "Pan",
    "LFO 1 Rate",
];

pub const ROUTER_SLOTS: usize = 10;
/// Points of the vector envelope: the start and four more.
pub const VECTOR_POINTS: usize = 5;

const fn wave(section: &'static str, default: usize) -> ParamSpec {
    choice("Waveform", section, WAVES, default)
}

params! {
    VOLUME => knob("Volume", "Output", -40.0, 6.0, -6.0, "dB"),
    VOICE_MODE => choice("Voice Mode", "Output", VOICE_MODES, 0),
    GLIDE => knob("Glide", "Output", 0.0, 2.0, 0.0, "s"),
    BEND_RANGE => int("Bend Range", "Output", 0.0, 24.0, 2.0, "st"),
    WAVE1 => wave("Oscillator 1", 0),
    SEMI1 => int("Semitones", "Oscillator 1", -36.0, 36.0, 0.0, "st"),
    FINE1 => knob("Fine Tune", "Oscillator 1", -50.0, 50.0, 0.0, "ct"),
    PW1 => knob("Pulse Width", "Oscillator 1", 0.05, 0.95, 0.5, ""),
    FM => amount("FM Amount", "Oscillator 1", 0.0),
    LEVEL1 => amount("Level", "Oscillator 1", 0.8),
    WAVE2 => wave("Oscillator 2", 1),
    SEMI2 => int("Semitones", "Oscillator 2", -36.0, 36.0, 0.0, "st"),
    FINE2 => knob("Fine Tune", "Oscillator 2", -50.0, 50.0, 7.0, "ct"),
    PW2 => knob("Pulse Width", "Oscillator 2", 0.05, 0.95, 0.4, ""),
    LEVEL2 => amount("Level", "Oscillator 2", 0.6),
    WAVE3 => wave("Oscillator 3", 0),
    SEMI3 => int("Semitones", "Oscillator 3", -36.0, 36.0, -12.0, "st"),
    FINE3 => knob("Fine Tune", "Oscillator 3", -50.0, 50.0, -5.0, "ct"),
    PW3 => knob("Pulse Width", "Oscillator 3", 0.05, 0.95, 0.5, ""),
    LEVEL3 => amount("Level", "Oscillator 3", 0.4),
    MODE1 => choice("Filter Mode", "Filter 1", FILTER_MODES, 0),
    CUTOFF1 => log("Cutoff", "Filter 1", 20.0, 20_000.0, 2_500.0, "Hz"),
    RESO1 => amount("Resonance", "Filter 1", 0.2),
    DRIVE1 => amount("Drive", "Filter 1", 0.0),
    CUTOFF2 => log("Cutoff", "Filter 2", 20.0, 20_000.0, 12_000.0, "Hz"),
    RESO2 => amount("Resonance", "Filter 2", 0.1),
    SLOPE2 => choice("Slope", "Filter 2", SLOPES, 1),
    ROUTING_MODE => choice("Filter Routing", "Filter 2", ROUTING, 0),
    ENV_TO_CUTOFF => knob("Envelope Amount", "Filter 1", -1.0, 1.0, 0.35, ""),
    DIST => choice("Type", "Distortion", DIST_TYPES, 0),
    DIST_AMOUNT => amount("Amount", "Distortion", 0.4),
    DIST_TONE => log("Tone", "Distortion", 500.0, 20_000.0, 8_000.0, "Hz"),
    ATTACK1 => log("Attack", "Envelope 1", 0.001, 10.0, 1.0, "s"),
    DECAY1 => log("Decay", "Envelope 1", 0.001, 10.0, 1.0, "s"),
    SUSTAIN1 => amount("Sustain", "Envelope 1", 1.0),
    RELEASE1 => log("Release", "Envelope 1", 0.001, 10.0, 0.5, "s"),
    ATTACK2 => log("Attack", "Envelope 2", 0.001, 10.0, 0.01, "s"),
    DECAY2 => log("Decay", "Envelope 2", 0.001, 10.0, 0.6, "s"),
    SUSTAIN2 => amount("Sustain", "Envelope 2", 0.3),
    RELEASE2 => log("Release", "Envelope 2", 0.001, 10.0, 0.3, "s"),
    ATTACK3 => log("Attack", "Envelope 3 (Amp)", 0.001, 10.0, 0.005, "s"),
    DECAY3 => log("Decay", "Envelope 3 (Amp)", 0.001, 10.0, 0.4, "s"),
    SUSTAIN3 => amount("Sustain", "Envelope 3 (Amp)", 0.8),
    RELEASE3 => log("Release", "Envelope 3 (Amp)", 0.001, 10.0, 0.25, "s"),
    LFO1_RATE => log("Rate", "LFO 1", 0.05, 40.0, 5.0, "Hz"),
    LFO1_WAVE => choice("Waveform", "LFO 1", LFO_WAVES, 0),
    LFO2_RATE => log("Rate", "LFO 2", 0.05, 40.0, 0.4, "Hz"),
    LFO2_WAVE => choice("Waveform", "LFO 2", LFO_WAVES, 1),
    PAD_X => hidden(-1.0, 1.0, 0.0),
    PAD_Y => hidden(-1.0, 1.0, 0.0),
    VECTOR_ON => toggle("Vector Envelope", "Vector", false),
    VECTOR_MIX => toggle("Oscillator Vector Mix", "Vector", false),
    VECTOR_LOOP => toggle("Loop", "Vector", false),
    VECTOR_SUSTAIN => int("Sustain Point", "Vector", 2.0, 5.0, 3.0, ""),
}

/// Index of the first vector point; each takes `POINT_FIELDS` settings.
pub const VECTOR_FIRST: usize = VECTOR_SUSTAIN + 1;
/// Time from the point before (s), pad X, pad Y.
pub const POINT_FIELDS: usize = 3;
/// Index of the first router slot; each takes `SLOT_FIELDS` settings.
pub const ROUTER_FIRST: usize = VECTOR_FIRST + VECTOR_POINTS * POINT_FIELDS;
/// Source, destination, amount.
pub const SLOT_FIELDS: usize = 3;

pub fn specs() -> &'static [ParamSpec] {
    static ALL: OnceLock<Vec<ParamSpec>> = OnceLock::new();
    ALL.get_or_init(|| {
        let mut all = SPECS.to_vec();
        const POINTS: [(f32, f32, f32); VECTOR_POINTS] = [
            (0.0, 0.0, 1.0),
            (0.6, -0.8, -0.6),
            (1.0, 0.8, -0.6),
            (1.5, 0.0, 0.0),
            (1.0, 0.0, 0.0),
        ];
        for (time, x, y) in POINTS {
            all.push(hidden(0.0, 10.0, time));
            all.push(hidden(-1.0, 1.0, x));
            all.push(hidden(-1.0, 1.0, y));
        }
        // A patch that sounds different at once: LFO 2 moves the pulse width, velocity opens
        // the filter.
        const ROUTES: [(usize, usize, f32); 2] = [(2, 6, 0.3), (6, 12, 0.3)];
        for i in 0..ROUTER_SLOTS {
            let (source, dest, amount) = ROUTES.get(i).copied().unwrap_or((0, 0, 0.0));
            all.push(ParamSpec {
                default: source as f32,
                ..choice("Source", "", SOURCES, 0)
            });
            all.push(ParamSpec {
                default: dest as f32,
                ..choice("Destination", "", DESTINATIONS, 0)
            });
            all.push(ParamSpec {
                default: amount,
                ..knob("Amount", "", -1.0, 1.0, 0.0, "")
            });
        }
        all
    })
}
