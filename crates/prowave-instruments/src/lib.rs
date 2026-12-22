//! Pro Wave's software instruments: pure DSP, no UI and no file I/O (it also builds for
//! wasm32). Each instrument is an [`Instrument`] made with [`create`] off the audio thread;
//! everything the audio thread calls afterwards does not allocate.
//!
//! Settings are one flat list of numbers per instrument, described by [`params`]; the editor
//! window draws them and the project file keeps them in that order.
#![deny(clippy::unwrap_used, clippy::expect_used)]

#[cfg(all(test, debug_assertions))]
#[global_allocator]
static ALLOC_GUARD: assert_no_alloc::AllocDisabler = assert_no_alloc::AllocDisabler;

pub mod alchemy;
pub mod clav;
mod delay;
mod dsp;
mod env;
pub mod es2;
mod expression;
#[cfg(test)]
mod expression_tests;
mod filter;
pub mod orchestra;
pub mod organ;
pub mod param;
pub mod retro;
pub mod sample;
pub mod sculpture;
#[cfg(test)]
mod testing;
pub mod ultrabeat;
mod voices;

pub use expression::NoteExpression;
pub use param::{ParamKind, ParamSpec};
pub use sample::Sample;

/// `number` of a live control that carries the MIDI channel (0-15) of the notes that follow;
/// instruments with an articulation set use it.
pub const CHANNEL_CONTROL: u8 = 131;
/// `number` of a control that gives an Articulation ID to the next note of a pitch: the value
/// is `pitch << 8 | id`, with id 0 for none.
pub const ARTICULATION_CONTROL: u8 = 132;
/// `number` of a control that gives the MIDI channel to the next note of a pitch sent to an
/// external instrument (MPE): the value is `pitch << 8 | channel`, channel 0-15 with 0 for the
/// track's own. The engine takes it; instruments never see it.
pub const NOTE_OUT_CHANNEL: u8 = 135;
/// `number` of a control that gives the MIDI channel (as [`NOTE_OUT_CHANNEL`]) to the next
/// controller of the track sent to an external instrument. The engine takes it.
pub const CONTROL_OUT_CHANNEL: u8 = 136;
/// `number` of a live pitch bend (0-16383, centre 8192).
pub const PITCH_BEND: u8 = 128;
/// `number` of channel pressure (0-127).
pub const PRESSURE: u8 = 129;

/// What the host tells an instrument before each sample.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Clock {
    /// Whether the transport is running.
    pub playing: bool,
    /// Position of the playhead in quarter notes.
    pub beat: f64,
    pub bpm: f32,
    /// Frequency of A4 in Hz.
    pub tuning_hz: f32,
}

impl Default for Clock {
    fn default() -> Self {
        Self {
            playing: false,
            beat: 0.0,
            bpm: 120.0,
            tuning_hz: 440.0,
        }
    }
}

/// A playing instrument.
pub trait Instrument: Send {
    /// Starts MIDI note `pitch` at velocity `vel` (1-127).
    fn note_on(&mut self, pitch: u8, vel: u8);
    /// Releases MIDI note `pitch`.
    fn note_off(&mut self, pitch: u8);
    /// Releases every sounding note.
    fn all_notes_off(&mut self);
    /// A MIDI controller 0-127 (value 0-127), [`PITCH_BEND`], [`PRESSURE`] or
    /// [`CHANNEL_CONTROL`].
    fn control(&mut self, _number: u8, _value: u16) {}
    /// Gives the sounding notes of `pitch` their own expression (MPE). Instruments whose notes
    /// share their tone generators (Vintage B3) and the drums leave it unheard.
    fn express(&mut self, _pitch: u8, _expression: NoteExpression) {}
    /// Sets setting `index` of [`params`]; the value is put into range, unknown indices are
    /// ignored.
    fn set_param(&mut self, index: usize, value: f32);
    fn clock(&mut self, _clock: &Clock) {}
    /// The next stereo frame.
    fn render(&mut self) -> (f32, f32);
}

/// The instruments of this crate.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Es2,
    Organ,
    Clav,
    RetroSynth,
    Sculpture,
    Alchemy,
    Ultrabeat,
    Strings,
    Horns,
}

impl Kind {
    pub const ALL: [Kind; 9] = [
        Kind::Es2,
        Kind::Organ,
        Kind::Clav,
        Kind::RetroSynth,
        Kind::Sculpture,
        Kind::Alchemy,
        Kind::Ultrabeat,
        Kind::Strings,
        Kind::Horns,
    ];

    /// The name shown in the instrument slot (Logic's names).
    pub fn name(self) -> &'static str {
        match self {
            Kind::Es2 => "ES2",
            Kind::Organ => "Vintage B3",
            Kind::Clav => "Vintage Clav",
            Kind::RetroSynth => "Retro Synth",
            Kind::Sculpture => "Sculpture",
            Kind::Alchemy => "Alchemy",
            Kind::Ultrabeat => "Ultrabeat",
            Kind::Strings => "Studio Strings",
            Kind::Horns => "Studio Horns",
        }
    }

    /// The short name kept in project files.
    pub fn id(self) -> &'static str {
        match self {
            Kind::Es2 => "es2",
            Kind::Organ => "b3",
            Kind::Clav => "clav",
            Kind::RetroSynth => "retro",
            Kind::Sculpture => "sculpture",
            Kind::Alchemy => "alchemy",
            Kind::Ultrabeat => "ultrabeat",
            Kind::Strings => "strings",
            Kind::Horns => "horns",
        }
    }

    pub fn from_id(id: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|k| k.id() == id)
    }
}

/// The settings of an instrument, in the order they are kept.
pub fn params(kind: Kind) -> &'static [ParamSpec] {
    match kind {
        Kind::Es2 => es2::specs(),
        Kind::Organ => organ::specs(),
        Kind::Clav => clav::specs(),
        Kind::RetroSynth => retro::specs(),
        Kind::Sculpture => sculpture::specs(),
        Kind::Alchemy => alchemy::specs(),
        Kind::Ultrabeat => ultrabeat::specs(),
        Kind::Strings => orchestra::specs(orchestra::Family::Strings),
        Kind::Horns => orchestra::specs(orchestra::Family::Horns),
    }
}

/// The default value of every setting.
pub fn defaults(kind: Kind) -> Vec<f32> {
    params(kind).iter().map(|p| p.default).collect()
}

/// `saved` put into range; missing settings start at their defaults.
pub fn clamped(kind: Kind, saved: &[f32]) -> Vec<f32> {
    params(kind)
        .iter()
        .enumerate()
        .map(|(i, p)| p.clamp(saved.get(i).copied().unwrap_or(p.default)))
        .collect()
}

/// Makes an instrument at `sample_rate` Hz. `sample` is the file the user loaded into an
/// instrument that plays one (Alchemy's source B); the others ignore it. Allocates.
pub fn create(
    kind: Kind,
    settings: &[f32],
    sample: Option<Sample>,
    sample_rate: f32,
) -> Box<dyn Instrument> {
    let sr = if sample_rate.is_finite() {
        sample_rate.clamp(16_000.0, 192_000.0)
    } else {
        48_000.0
    };
    let p = clamped(kind, settings);
    match kind {
        Kind::Es2 => Box::new(es2::Es2::new(p, sr)),
        Kind::Organ => Box::new(organ::Organ::new(p, sr)),
        Kind::Clav => Box::new(clav::Clav::new(p, sr)),
        Kind::RetroSynth => Box::new(retro::Retro::new(p, sr)),
        Kind::Sculpture => Box::new(sculpture::Sculpture::new(p, sr)),
        Kind::Alchemy => Box::new(alchemy::Alchemy::new(p, sample, sr)),
        Kind::Ultrabeat => Box::new(ultrabeat::Ultrabeat::new(p, sr)),
        Kind::Strings => Box::new(orchestra::Orchestra::new(orchestra::Family::Strings, p, sr)),
        Kind::Horns => Box::new(orchestra::Orchestra::new(orchestra::Family::Horns, p, sr)),
    }
}

/// Every text the settings show, for translation.
pub fn all_texts() -> Vec<&'static str> {
    let mut out: Vec<&'static str> = Vec::new();
    for kind in Kind::ALL {
        for p in params(kind) {
            let mut add = |t: &'static str| {
                // Codes such as "V1", "1/8T" or "LFO" read the same in every language.
                let words = t
                    .as_bytes()
                    .windows(2)
                    .any(|w| w.iter().all(u8::is_ascii_lowercase));
                if words && !out.contains(&t) {
                    out.push(t);
                }
            };
            if !matches!(p.kind, ParamKind::Hidden) {
                add(p.name);
                add(p.section);
            }
            if let ParamKind::Choice(names) = p.kind {
                names.iter().for_each(|n| add(n));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_instrument_has_sensible_settings() {
        for kind in Kind::ALL {
            let specs = params(kind);
            assert!(!specs.is_empty(), "{kind:?}");
            for p in specs {
                assert!(p.min < p.max, "{kind:?} {}", p.name);
                assert!(
                    (p.min..=p.max).contains(&p.default),
                    "{kind:?} {} {}",
                    p.name,
                    p.default
                );
                if let ParamKind::Choice(names) = p.kind {
                    assert_eq!(names.len() as f32 - 1.0, p.max - p.min, "{}", p.name);
                }
            }
            assert_eq!(Kind::from_id(kind.id()), Some(kind));
        }
    }

    #[test]
    fn broken_saved_settings_are_put_into_range() {
        let bad = [f32::NAN, f32::INFINITY, -1e30];
        for kind in Kind::ALL {
            for (v, p) in clamped(kind, &bad).iter().zip(params(kind)) {
                assert!((p.min..=p.max).contains(v), "{kind:?} {} {v}", p.name);
            }
        }
    }

    #[test]
    fn every_instrument_plays_and_does_not_allocate() {
        for kind in Kind::ALL {
            let mut inst = create(kind, &[], None, 48_000.0);
            let mut peak = 0.0f32;
            assert_no_alloc::assert_no_alloc(|| {
                inst.clock(&Clock {
                    playing: true,
                    ..Clock::default()
                });
                inst.note_on(48, 100);
                inst.note_on(55, 90);
                inst.control(PITCH_BEND, 9000);
                inst.control(1, 64);
                inst.control(64, 127);
                for i in 0..48_000 {
                    inst.clock(&Clock {
                        playing: true,
                        beat: i as f64 / 24_000.0,
                        ..Clock::default()
                    });
                    let (l, r) = inst.render();
                    peak = peak.max(l.abs()).max(r.abs());
                }
                inst.note_off(48);
                inst.note_off(55);
                inst.control(64, 0);
                for p in 0..params(kind).len() {
                    inst.set_param(p, params(kind)[p].max);
                    let _ = inst.render();
                    inst.set_param(p, params(kind)[p].min);
                    let _ = inst.render();
                }
                inst.all_notes_off();
            });
            assert!(peak > 0.02 && peak < 4.0, "{kind:?}: peak {peak}");
        }
    }
}
