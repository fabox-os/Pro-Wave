//! The numbers of the inspector, those dragged up and down: what each reads, its range, what a
//! double click gives back and where a new value goes. A drag moves them in whole steps.
use crate::i18n::{tr, trf};
use crate::model::{Project, RegionParams, Track, TrackParams, MAX_REGION_GAIN, MIN_REGION_GAIN};
use crate::sampler_load::SamplerSource;
use prowave_document::region_midi::{Dynamics, Gate, SWING_RANGE, TICK_RANGE};

/// Fade lengths move in 1/16 notes.
const FADE_STEPS_PER_BEAT: i32 = 4;

/// A field's value and what may be done with it.
#[derive(Clone, PartialEq, Debug)]
pub struct Number {
    pub value: i32,
    pub range: (i32, i32),
    pub default: i32,
    pub text: String,
    pub enabled: bool,
}

fn number(value: i32, range: (i32, i32), default: i32, text: String, enabled: bool) -> Number {
    Number {
        value,
        range,
        default,
        text,
        enabled,
    }
}

/// "+3", "-3", or nothing for 0.
pub fn signed(v: i32) -> String {
    match v {
        0 => String::new(),
        v if v > 0 => format!("+{v}"),
        v => v.to_string(),
    }
}

/// The name of MIDI key `key` as Logic writes it: 0 is C-2, 60 is C3.
pub fn note_name(key: u8) -> String {
    const NAMES: [&str; 12] = [
        "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
    ];
    format!(
        "{}{}",
        NAMES[usize::from(key % 12)],
        i32::from(key / 12) - 2
    )
}

pub fn gain_text(db: f32) -> String {
    if db == 0.0 {
        "0 dB".into()
    } else {
        format!("{db:+.1} dB")
    }
}

/// A fade of `beats` at `bpm`, in milliseconds like Logic shows it.
pub fn fade_text(beats: f32, bpm: f32) -> String {
    if beats <= 0.0 {
        "0".into()
    } else {
        format!("{:.0} ms", beats * 60_000.0 / bpm.max(1.0))
    }
}

pub fn dynamics_text(d: Dynamics) -> String {
    match d {
        Dynamics::Percent(pct) => format!("{pct}%"),
        Dynamics::Fixed => tr("Fixed").into(),
    }
}

pub fn gate_text(g: Gate) -> String {
    match g {
        Gate::Percent(pct) => format!("{pct}%"),
        Gate::Legato => tr("Legato").into(),
        Gate::Fixed => tr("Fixed").into(),
    }
}

fn ticks_text(v: i16) -> String {
    if v > 0 {
        format!("+{v}")
    } else {
        v.to_string()
    }
}

/// What the Region Inspector's rows depend on: what kind of region is selected.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct RegionKind {
    pub has: bool,
    pub midi: bool,
    pub audio: bool,
    /// Transpose works: a MIDI region, or a loop that follows the project.
    pub pitched: bool,
    /// The longest fade, in steps.
    pub max_fade: i32,
    /// The tempo at the region's start.
    pub bpm: f32,
}

impl RegionKind {
    /// Of the region `sel` (track and region), `None` when none is selected.
    pub fn of(p: &Project, sel: Option<(usize, usize)>) -> Self {
        let is_audio = sel.is_some_and(|(t, r)| {
            p.tracks[t].regions[r].audio.is_some()
                || p.tracks[t].kind == crate::model::TrackKind::Audio
        });
        let has = sel.is_some();
        let midi = has && !is_audio;
        let (start_beat, len_beats) = sel.map_or((0.0, 0.0), |(t, r)| {
            let reg = &p.tracks[t].regions[r];
            (p.region_start_beats(reg), p.region_len_beats(reg))
        });
        Self {
            has,
            midi,
            audio: has && is_audio,
            pitched: midi
                || sel.is_some_and(|(t, r)| crate::loops::follows(&p.tracks[t].regions[r])),
            max_fade: ((len_beats * f64::from(FADE_STEPS_PER_BEAT)) as i32).max(0),
            bpm: p.tempo_at(start_beat),
        }
    }
}

/// A number of the selected region.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RegionNum {
    Transpose,
    Velocity,
    Gain,
    FadeIn,
    FadeOut,
    Swing,
    QVelocity,
    QLength,
    Flam,
    QRange,
    Strength,
}

impl RegionNum {
    pub fn get(self, params: &RegionParams, kind: &RegionKind) -> Number {
        let m = &params.midi;
        let grooved = kind.midi && m.groove.is_some();
        match self {
            Self::Transpose => {
                let v = i32::from(params.transpose);
                number(v, (-96, 96), 0, signed(v), kind.pitched)
            }
            Self::Velocity => {
                let v = i32::from(params.velocity);
                number(v, (-99, 99), 0, signed(v), kind.midi)
            }
            Self::Gain => number(
                (params.gain_db * 2.0).round() as i32,
                (
                    (MIN_REGION_GAIN * 2.0) as i32,
                    (MAX_REGION_GAIN * 2.0) as i32,
                ),
                0,
                gain_text(params.gain_db),
                kind.audio,
            ),
            Self::FadeIn | Self::FadeOut => {
                let beats = if self == Self::FadeIn {
                    params.fade_in
                } else {
                    params.fade_out
                };
                number(
                    (beats * FADE_STEPS_PER_BEAT as f32).round() as i32,
                    (0, kind.max_fade),
                    0,
                    fade_text(beats, kind.bpm),
                    kind.audio,
                )
            }
            Self::Swing => number(
                i32::from(m.q_swing),
                SWING_RANGE,
                50,
                format!("{}%", m.q_swing),
                kind.midi && params.quantize.is_some(),
            ),
            Self::QVelocity | Self::QLength => {
                let v = if self == Self::QVelocity {
                    m.q_velocity
                } else {
                    m.q_length
                };
                number(i32::from(v), (-100, 100), 0, format!("{v}%"), grooved)
            }
            Self::Flam => number(
                i32::from(m.q_flam),
                TICK_RANGE,
                0,
                ticks_text(m.q_flam),
                kind.midi,
            ),
            Self::QRange => number(
                i32::from(m.q_range),
                TICK_RANGE,
                0,
                ticks_text(m.q_range),
                kind.midi,
            ),
            Self::Strength => number(
                i32::from(m.q_strength),
                (0, 100),
                100,
                format!("{}%", m.q_strength),
                kind.midi,
            ),
        }
    }

    /// Puts the value of a drag into `params`; `v` is within the range.
    pub fn set(self, params: &mut RegionParams, v: i32) {
        let m = &mut params.midi;
        match self {
            Self::Transpose => params.transpose = v as i8,
            Self::Velocity => params.velocity = v as i8,
            Self::Gain => params.gain_db = v as f32 / 2.0,
            Self::FadeIn => params.fade_in = v as f32 / FADE_STEPS_PER_BEAT as f32,
            Self::FadeOut => params.fade_out = v as f32 / FADE_STEPS_PER_BEAT as f32,
            Self::Swing => m.q_swing = v as u8,
            Self::QVelocity => m.q_velocity = v as i8,
            Self::QLength => m.q_length = v as i8,
            Self::Flam => m.q_flam = v as i16,
            Self::QRange => m.q_range = v as i16,
            Self::Strength => m.q_strength = v as u8,
        }
    }
}

/// A number of the selected track's playback: what the engine song is built with.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TrackNum {
    Transpose,
    Velocity,
    KeyLow,
    KeyHigh,
    VelLow,
    VelHigh,
    Delay,
}

impl TrackNum {
    pub fn get(self, tp: &TrackParams) -> Number {
        match self {
            Self::Transpose => {
                let v = i32::from(tp.transpose);
                number(v, (-96, 96), 0, signed(v), true)
            }
            Self::Velocity => {
                let v = i32::from(tp.velocity);
                number(v, (-99, 99), 0, signed(v), true)
            }
            Self::KeyLow => {
                let (lo, hi) = tp.key_limit;
                number(lo.into(), (0, hi.into()), 0, note_name(lo), true)
            }
            Self::KeyHigh => {
                let (lo, hi) = tp.key_limit;
                number(hi.into(), (lo.into(), 127), 127, note_name(hi), true)
            }
            Self::VelLow => {
                let (lo, hi) = tp.vel_limit;
                number(lo.into(), (1, hi.into()), 1, lo.to_string(), true)
            }
            Self::VelHigh => {
                let (lo, hi) = tp.vel_limit;
                number(hi.into(), (lo.into(), 127), 127, hi.to_string(), true)
            }
            Self::Delay => {
                let max = i32::from(crate::track_delay::MAX_MS);
                let ms = i32::from(tp.delay_ms);
                let text = match ms {
                    0 => String::new(),
                    ms => trf("{} ms", &[&signed(ms)]),
                };
                number(ms, (-max, max), 0, text, true)
            }
        }
    }

    pub fn set(self, tp: &mut TrackParams, v: i32) {
        match self {
            Self::Transpose => tp.transpose = v as i8,
            Self::Velocity => tp.velocity = v as i8,
            Self::KeyLow => tp.key_limit.0 = v as u8,
            Self::KeyHigh => tp.key_limit.1 = v as u8,
            Self::VelLow => tp.vel_limit.0 = v as u8,
            Self::VelHigh => tp.vel_limit.1 = v as u8,
            Self::Delay => tp.delay_ms = v as i16,
        }
    }
}

/// The Sampler's dials as inspector rows: dial, name, drag steps per unit and range in steps.
pub type SamplerRow = (usize, &'static str, f32, (i32, i32));

pub const SAMPLER_ROWS: [SamplerRow; prowave_engine::sampler::PARAMS] = [
    (
        prowave_engine::sampler::dial::LEVEL,
        "Level:",
        2.0,
        (-48, 24),
    ),
    (
        prowave_engine::sampler::dial::ATTACK,
        "Attack:",
        1.0,
        (0, 2000),
    ),
    (
        prowave_engine::sampler::dial::RELEASE,
        "Release:",
        1.0,
        (0, 5000),
    ),
];

/// The text of a Sampler dial at `steps`.
pub fn sampler_text(dial: usize, steps: i32) -> String {
    match dial {
        prowave_engine::sampler::dial::LEVEL => format!("{:+.1} dB", steps as f32 / 2.0),
        _ => format!("{steps} ms"),
    }
}

/// The Electric Piano's dials as inspector rows: dial, name, drag steps per unit, range in
/// steps.
pub type PianoRow = (usize, &'static str, f32, (i32, i32));

pub const PIANO_ROWS: [PianoRow; prowave_engine::epiano::PARAMS] = [
    (
        prowave_engine::epiano::dial::TREMOLO_DEPTH,
        "Tremolo:",
        100.0,
        (0, 100),
    ),
    (
        prowave_engine::epiano::dial::TREMOLO_RATE,
        "Tremolo Rate:",
        10.0,
        (10, 100),
    ),
    (prowave_engine::epiano::dial::BARK, "Bark:", 100.0, (0, 100)),
    (prowave_engine::epiano::dial::TONE, "Tone:", 100.0, (0, 100)),
    (
        prowave_engine::epiano::dial::DECAY,
        "Decay:",
        100.0,
        (50, 200),
    ),
    (
        prowave_engine::epiano::dial::LEVEL,
        "Level:",
        2.0,
        (-24, 12),
    ),
];

/// The text of an Electric Piano dial at `steps` (see [`PIANO_ROWS`]).
pub fn piano_text(dial: usize, steps: i32) -> String {
    use prowave_engine::epiano::dial as d;
    match dial {
        d::TREMOLO_RATE => format!("{:.1} Hz", steps as f32 / 10.0),
        d::DECAY => format!("{:.2}x", steps as f32 / 100.0),
        d::LEVEL => format!("{:+.1} dB", steps as f32 / 2.0),
        _ => format!("{steps} %"),
    }
}

/// A number of the sound a track makes or sends its notes to. Changing one does not rebuild the
/// engine song.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SoundNum {
    /// External MIDI: the channel, the program (128 is Off) and the bank (16384 is Off).
    MidiChannel,
    MidiProgram,
    MidiBank,
    /// The Electric Piano's dial, by its row of [`PIANO_ROWS`].
    Piano(usize),
    /// The Sampler's dial, by its row of [`SAMPLER_ROWS`].
    Sampler(usize),
    /// A single sample's root key and whether it loops.
    RootKey,
    SampleLoop,
}

impl SoundNum {
    /// The number of `t`, `None` when the track has no such thing.
    pub fn get(self, t: &Track) -> Option<Number> {
        Some(match self {
            Self::MidiChannel => {
                let channel = t.midi_channel.clamp(1, 16);
                number(channel.into(), (1, 16), 1, channel.to_string(), true)
            }
            Self::MidiProgram => {
                let program = t.midi_program.map_or(128, i32::from);
                number(program, (0, 128), 128, off_or(program, 128), true)
            }
            Self::MidiBank => {
                let bank = t.midi_bank.map_or(16384, i32::from);
                number(bank, (0, 16384), 16384, off_or(bank, 16384), true)
            }
            Self::Piano(row) => {
                let dials = t.epiano?.params;
                let &(dial, _, per_unit, range) = PIANO_ROWS.get(row)?;
                let steps = (dials[dial] * per_unit).round() as i32;
                let default = (prowave_engine::epiano::defaults()[dial] * per_unit).round() as i32;
                number(steps, range, default, piano_text(dial, steps), true)
            }
            Self::Sampler(row) => {
                let params = t.sampler.as_ref()?.params;
                let &(dial, _, per_unit, range) = SAMPLER_ROWS.get(row)?;
                let steps = (params[dial] * per_unit).round() as i32;
                let default = (prowave_engine::sampler::defaults()[dial] * per_unit).round() as i32;
                number(steps, range, default, sampler_text(dial, steps), true)
            }
            Self::RootKey => match &t.sampler.as_ref()?.source {
                SamplerSource::Audio { root, .. } => {
                    number((*root).into(), (0, 127), 60, note_name(*root), true)
                }
                _ => return None,
            },
            Self::SampleLoop => match &t.sampler.as_ref()?.source {
                SamplerSource::Audio { looped, .. } => {
                    let text = if *looped { tr("On") } else { tr("Off") };
                    number(i32::from(*looped), (0, 1), 0, text.to_string(), true)
                }
                _ => return None,
            },
        })
    }

    pub fn set(self, t: &mut Track, v: i32) {
        match self {
            Self::MidiChannel => t.midi_channel = v as u8,
            Self::MidiProgram => t.midi_program = (v < 128).then_some(v as u8),
            Self::MidiBank => t.midi_bank = (v < 16384).then_some(v as u16),
            Self::Piano(row) => {
                if let (Some(ep), Some(&(dial, _, per_unit, _))) =
                    (t.epiano.as_mut(), PIANO_ROWS.get(row))
                {
                    let mut dials = ep.params;
                    dials[dial] = v as f32 / per_unit;
                    ep.params = prowave_engine::epiano::clamp(dials);
                }
            }
            Self::Sampler(row) => {
                if let (Some(sampler), Some(&(dial, _, per_unit, _))) =
                    (t.sampler.as_mut(), SAMPLER_ROWS.get(row))
                {
                    sampler.params[dial] = v as f32 / per_unit;
                }
            }
            Self::RootKey | Self::SampleLoop => {
                if let Some(sampler) = t.sampler.as_mut() {
                    // The source is the same file: only its setting changes (the sound is
                    // made again).
                    if let SamplerSource::Audio { root, looped, .. } = &mut sampler.source {
                        match self {
                            Self::RootKey => *root = v.clamp(0, 127) as u8,
                            _ => *looped = v != 0,
                        }
                    }
                }
            }
        }
    }
}

fn off_or(value: i32, off: i32) -> String {
    if value == off {
        tr("Off").to_string()
    } else {
        value.to_string()
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod name_tests;
