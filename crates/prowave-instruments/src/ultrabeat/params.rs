//! Ultrabeat's settings: the sequencer, seventeen settings for each of the 25 voices and
//! the steps of the pattern (a velocity for each voice and step).
use super::kit::{self, KIT};
use crate::param::{amount, choice, hidden, int, knob, log, toggle, ParamSpec};
use std::sync::OnceLock;

/// Drum voices 1 to 24 play on MIDI notes 36 to 59; voice 25 plays from note 60 up, at the
/// pitch of the key.
pub const VOICE_COUNT: usize = 25;
pub const FIRST_NOTE: u8 = 36;
/// The note where voice 25 sounds at its own pitch.
pub const CHROMATIC_ROOT: u8 = 60;
pub const STEPS: usize = 32;

pub const WAVES: &[&str] = &["Sine", "Triangle", "Sawtooth", "Square"];
pub const FILTERS: &[&str] = &["Lowpass", "Highpass", "Bandpass"];
pub const RATES: &[&str] = &["1/8", "1/16", "1/32"];
/// Beats of each step rate.
pub const RATE_BEATS: [f64; 3] = [0.5, 0.25, 0.125];

pub const SEQ_ON: usize = 0;
pub const SEQ_LENGTH: usize = 1;
pub const SEQ_RATE: usize = 2;
pub const SWING: usize = 3;
pub const VOLUME: usize = 4;
const GLOBALS: usize = 5;

// The fields of a voice.
pub const PITCH: usize = 0;
pub const PITCH_AMOUNT: usize = 1;
pub const PITCH_DECAY: usize = 2;
pub const WAVE: usize = 3;
pub const FM_AMOUNT: usize = 4;
pub const FM_RATIO: usize = 5;
pub const TONE: usize = 6;
pub const NOISE: usize = 7;
pub const FILTER: usize = 8;
pub const CUTOFF: usize = 9;
pub const RESO: usize = 10;
pub const DRIVE: usize = 11;
pub const ATTACK: usize = 12;
pub const DECAY: usize = 13;
pub const LEVEL: usize = 14;
pub const PAN: usize = 15;
/// Voices of one group cut each other off (0: none).
pub const CHOKE: usize = 16;
pub const FIELDS: usize = 17;

/// The index of `field` of `voice`.
pub const fn voice_param(voice: usize, field: usize) -> usize {
    GLOBALS + voice * FIELDS + field
}

/// The index of the velocity of `voice` at `step` (0: rest).
pub const fn step_param(voice: usize, step: usize) -> usize {
    GLOBALS + VOICE_COUNT * FIELDS + voice * STEPS + step
}

fn field(f: usize) -> ParamSpec {
    const S: &str = "Voice";
    match f {
        PITCH => knob("Pitch", S, 12.0, 120.0, 45.0, ""),
        PITCH_AMOUNT => knob("Pitch Envelope", S, 0.0, 60.0, 0.0, "st"),
        PITCH_DECAY => log("Pitch Decay", S, 0.002, 1.0, 0.05, "s"),
        WAVE => choice("Waveform", S, WAVES, 0),
        FM_AMOUNT => knob("FM Amount", S, 0.0, 10.0, 0.0, ""),
        FM_RATIO => knob("FM Ratio", S, 0.25, 12.0, 1.4, ""),
        TONE => amount("Tone Level", S, 1.0),
        NOISE => amount("Noise Level", S, 0.0),
        FILTER => choice("Filter Type", S, FILTERS, 0),
        CUTOFF => log("Cutoff", S, 30.0, 18_000.0, 18_000.0, "Hz"),
        RESO => amount("Resonance", S, 0.1),
        DRIVE => amount("Drive", S, 0.0),
        ATTACK => log("Attack", S, 0.000_5, 1.0, 0.001, "s"),
        DECAY => log("Decay", S, 0.01, 4.0, 0.25, "s"),
        LEVEL => amount("Level", S, 0.8),
        PAN => knob("Pan", S, -1.0, 1.0, 0.0, ""),
        _ => int("Choke Group", S, 0.0, 4.0, 0.0, ""),
    }
}

pub fn specs() -> &'static [ParamSpec] {
    static ALL: OnceLock<Vec<ParamSpec>> = OnceLock::new();
    ALL.get_or_init(|| {
        let mut all = vec![
            toggle("Sequencer", "Sequencer", false),
            int("Pattern Length", "Sequencer", 1.0, STEPS as f32, 16.0, ""),
            choice("Step Rate", "Sequencer", RATES, 1),
            amount("Swing", "Sequencer", 0.0),
            knob("Volume", "Sequencer", -40.0, 6.0, -4.0, "dB"),
        ];
        for voice in &KIT {
            let values = voice.values();
            for (f, value) in values.into_iter().enumerate() {
                let spec = field(f);
                all.push(ParamSpec {
                    default: spec.clamp(value),
                    // Drawn by the voice editor, not with the other knobs.
                    section: "",
                    ..spec
                });
            }
        }
        for voice in 0..VOICE_COUNT {
            for step in 0..STEPS {
                let v = kit::pattern(voice, step);
                all.push(hidden(0.0, 127.0, v));
            }
        }
        all
    })
}
