//! The pedals the Pedalboard offers: names, groups and knobs. All of them are Pro Wave's own
//! designs; knobs run from 0 to 10.

/// One pedal of the list.
#[derive(Debug)]
pub struct PedalInfo {
    pub name: &'static str,
    pub group: &'static str,
    /// Knob names; an empty one is not shown.
    pub knobs: [&'static str; 4],
    pub defaults: [f32; 4],
}

const fn pedal(
    name: &'static str,
    group: &'static str,
    knobs: [&'static str; 4],
    defaults: [f32; 4],
) -> PedalInfo {
    PedalInfo {
        name,
        group,
        knobs,
        defaults,
    }
}

/// The groups, in the order of the pedal menu.
pub const GROUPS: [&str; 6] = ["Drive", "Dynamics", "Filter", "Modulation", "Pitch", "Time"];

/// The pedals; a slot holds a number from 1 (0 is an empty slot), this list's position plus
/// one. Numbers are saved in projects: only add at the end.
pub const PEDALS: [PedalInfo; 38] = [
    pedal(
        "Clean Boost",
        "Drive",
        ["Gain", "Tone", "Low Cut", "Level"],
        [4.0, 5.0, 0.0, 5.0],
    ),
    pedal(
        "Treble Booster",
        "Drive",
        ["Boost", "Frequency", "", "Level"],
        [5.0, 5.0, 0.0, 5.0],
    ),
    pedal(
        "Overdrive",
        "Drive",
        ["Drive", "Tone", "Bass", "Level"],
        [5.0, 5.0, 5.0, 5.0],
    ),
    pedal(
        "Mid Overdrive",
        "Drive",
        ["Drive", "Tone", "Mids", "Level"],
        [5.0, 5.0, 6.0, 5.0],
    ),
    pedal(
        "Soft Drive",
        "Drive",
        ["Drive", "Tone", "Warmth", "Level"],
        [4.0, 5.0, 5.0, 5.0],
    ),
    pedal(
        "Distortion",
        "Drive",
        ["Dist", "Tone", "Mids", "Level"],
        [6.0, 5.0, 5.0, 4.0],
    ),
    pedal(
        "Metal Distortion",
        "Drive",
        ["Dist", "Low", "High", "Level"],
        [7.0, 6.0, 6.0, 4.0],
    ),
    pedal(
        "Fuzz",
        "Drive",
        ["Fuzz", "Tone", "Bias", "Level"],
        [7.0, 5.0, 5.0, 4.0],
    ),
    pedal(
        "Octave Fuzz",
        "Drive",
        ["Fuzz", "Octave", "Tone", "Level"],
        [6.0, 6.0, 5.0, 4.0],
    ),
    pedal(
        "Compressor",
        "Dynamics",
        ["Sustain", "Attack", "Blend", "Level"],
        [5.0, 3.0, 10.0, 5.0],
    ),
    pedal(
        "Sustainer",
        "Dynamics",
        ["Sustain", "Tone", "", "Level"],
        [6.0, 5.0, 0.0, 5.0],
    ),
    pedal(
        "Noise Gate",
        "Dynamics",
        ["Threshold", "Release", "Depth", "Level"],
        [3.0, 4.0, 10.0, 5.0],
    ),
    pedal(
        "Volume",
        "Dynamics",
        ["Volume", "", "", ""],
        [8.0, 0.0, 0.0, 0.0],
    ),
    pedal(
        "Limiter",
        "Dynamics",
        ["Ceiling", "Release", "", "Level"],
        [7.0, 4.0, 0.0, 5.0],
    ),
    pedal(
        "Wah",
        "Filter",
        ["Position", "Q", "Range", "Level"],
        [5.0, 6.0, 5.0, 5.0],
    ),
    pedal(
        "Auto Wah",
        "Filter",
        ["Sensitivity", "Q", "Range", "Down"],
        [6.0, 6.0, 6.0, 0.0],
    ),
    pedal(
        "Touch Filter",
        "Filter",
        ["Sensitivity", "Resonance", "Frequency", "Mix"],
        [6.0, 7.0, 3.0, 10.0],
    ),
    pedal(
        "Graphic EQ",
        "Filter",
        ["Low", "Low Mid", "High Mid", "High"],
        [5.0, 5.0, 5.0, 5.0],
    ),
    pedal(
        "Tone Control",
        "Filter",
        ["Bass", "Treble", "", "Level"],
        [5.0, 5.0, 0.0, 5.0],
    ),
    pedal(
        "Formant Filter",
        "Filter",
        ["Vowel", "Rate", "Depth", "Mix"],
        [3.0, 2.0, 0.0, 10.0],
    ),
    pedal(
        "Chorus",
        "Modulation",
        ["Rate", "Depth", "Delay", "Mix"],
        [3.0, 5.0, 4.0, 5.0],
    ),
    pedal(
        "Flanger",
        "Modulation",
        ["Rate", "Depth", "Feedback", "Mix"],
        [2.0, 6.0, 6.0, 5.0],
    ),
    pedal(
        "Phaser",
        "Modulation",
        ["Rate", "Depth", "Feedback", "Mix"],
        [3.0, 7.0, 4.0, 5.0],
    ),
    pedal(
        "Vibrato",
        "Modulation",
        ["Rate", "Depth", "", "Level"],
        [6.0, 4.0, 0.0, 5.0],
    ),
    pedal(
        "Tremolo",
        "Modulation",
        ["Rate", "Depth", "Shape", "Level"],
        [5.0, 7.0, 3.0, 5.0],
    ),
    pedal(
        "Rotary",
        "Modulation",
        ["Speed", "Depth", "Balance", "Mix"],
        [3.0, 6.0, 5.0, 8.0],
    ),
    pedal(
        "Vibe",
        "Modulation",
        ["Rate", "Depth", "Color", "Mix"],
        [3.0, 7.0, 5.0, 5.0],
    ),
    pedal(
        "Ring Mod",
        "Modulation",
        ["Frequency", "Fine", "", "Mix"],
        [3.0, 5.0, 0.0, 5.0],
    ),
    pedal(
        "Octaver",
        "Pitch",
        ["Octave 1", "Octave 2", "Tone", "Dry"],
        [6.0, 0.0, 4.0, 8.0],
    ),
    pedal(
        "Pitch Shifter",
        "Pitch",
        ["Semitones", "Fine", "Tone", "Mix"],
        [8.0, 5.0, 8.0, 5.0],
    ),
    pedal(
        "Harmonizer",
        "Pitch",
        ["Voice 1", "Voice 2", "Tone", "Mix"],
        [7.0, 8.0, 7.0, 5.0],
    ),
    pedal(
        "Analog Delay",
        "Time",
        ["Time", "Repeat", "Tone", "Mix"],
        [4.0, 4.0, 4.0, 4.0],
    ),
    pedal(
        "Digital Delay",
        "Time",
        ["Time", "Repeat", "", "Mix"],
        [4.0, 4.0, 0.0, 4.0],
    ),
    pedal(
        "Tape Echo",
        "Time",
        ["Time", "Repeat", "Wow", "Mix"],
        [4.0, 5.0, 4.0, 4.0],
    ),
    pedal(
        "Ping-Pong Delay",
        "Time",
        ["Time", "Repeat", "Tone", "Mix"],
        [4.0, 5.0, 7.0, 4.0],
    ),
    pedal(
        "Spring Reverb",
        "Time",
        ["Decay", "Tone", "Drip", "Mix"],
        [5.0, 5.0, 5.0, 3.0],
    ),
    pedal(
        "Plate Reverb",
        "Time",
        ["Decay", "Tone", "Size", "Mix"],
        [5.0, 6.0, 5.0, 3.0],
    ),
    pedal(
        "Bit Crusher",
        "Drive",
        ["Bits", "Rate", "", "Mix"],
        [6.0, 3.0, 0.0, 10.0],
    ),
];
