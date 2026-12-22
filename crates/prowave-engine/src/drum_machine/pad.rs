//! What a pad plays and how: the drum kinds, one pad's sound settings and the starting kit of 48
//! pads on the keys 36 to 83 (the General MIDI percussion layout).
//!
//! A pad's channel strip (level, pan, effects, sends) is not here: each pad plays into a strip of
//! its own in the mixer (see [`super::DrumMachine::set_channels`]).

use crate::sampler::FilterMode;

/// Pads, and the key of the first one.
pub const PADS: usize = 48;
/// Pads shown together (a bank).
pub const BANK: usize = 16;
pub const FIRST_KEY: u8 = 36;
/// The highest choke group number.
pub const MAX_CHOKE: u8 = 8;

/// What a pad plays.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PadKind {
    Kick,
    Snare,
    Clap,
    ClosedHat,
    OpenHat,
    Tom,
    Cymbal,
    Cowbell,
    Rim,
    Shaker,
    Tambourine,
    Conga,
    Woodblock,
    Triangle,
    /// Nothing: a pad waiting for a sample.
    Empty,
    /// A Quick Sampler.
    Sample,
}

impl PadKind {
    pub const ALL: [PadKind; 16] = [
        PadKind::Kick,
        PadKind::Snare,
        PadKind::Clap,
        PadKind::ClosedHat,
        PadKind::OpenHat,
        PadKind::Tom,
        PadKind::Cymbal,
        PadKind::Cowbell,
        PadKind::Rim,
        PadKind::Shaker,
        PadKind::Tambourine,
        PadKind::Conga,
        PadKind::Woodblock,
        PadKind::Triangle,
        PadKind::Empty,
        PadKind::Sample,
    ];

    /// The name shown on a pad.
    pub fn name(self) -> &'static str {
        match self {
            PadKind::Kick => "Kick",
            PadKind::Snare => "Snare",
            PadKind::Clap => "Clap",
            PadKind::ClosedHat => "Closed Hi-Hat",
            PadKind::OpenHat => "Open Hi-Hat",
            PadKind::Tom => "Tom",
            PadKind::Cymbal => "Cymbal",
            PadKind::Cowbell => "Cowbell",
            PadKind::Rim => "Rim Shot",
            PadKind::Shaker => "Shaker",
            PadKind::Tambourine => "Tambourine",
            PadKind::Conga => "Conga",
            PadKind::Woodblock => "Woodblock",
            PadKind::Triangle => "Triangle",
            PadKind::Empty => "Empty Pad",
            PadKind::Sample => "Sample",
        }
    }

    /// The kind with this name (as saved in a project).
    pub fn from_name(name: &str) -> Option<PadKind> {
        PadKind::ALL
            .into_iter()
            .find(|k| k.name().eq_ignore_ascii_case(name.trim()))
    }

    /// A new pad of this kind with its natural settings.
    pub fn settings(self) -> PadSettings {
        let (tone, choke) = match self {
            PadKind::Kick => (0.5, 0),
            PadKind::Snare => (0.6, 0),
            PadKind::Clap => (0.5, 0),
            PadKind::ClosedHat => (0.6, 1),
            PadKind::OpenHat => (0.6, 1),
            PadKind::Tom => (0.4, 0),
            PadKind::Cymbal => (0.6, 0),
            PadKind::Cowbell => (0.5, 0),
            _ => (0.5, 0),
        };
        PadSettings {
            kind: self,
            tune: 0.0,
            decay: 1.0,
            tone,
            attack_ms: 0.0,
            choke,
            filter: None,
            cutoff_hz: 8_000.0,
            resonance: 0.0,
        }
    }
}

/// One pad's sound settings. A sample pad's own are in its Quick Sampler; of these it takes
/// Tune and the Choke group.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PadSettings {
    pub kind: PadKind,
    /// Pitch in semitones, -12 to 12.
    pub tune: f32,
    /// How long a synthesized drum rings, 0.2 to 4 times its natural time.
    pub decay: f32,
    /// A synthesized drum's brightness, 0 to 1 (the meaning depends on the drum).
    pub tone: f32,
    /// A synthesized drum's fade in.
    pub attack_ms: f32,
    /// Choke group, 0 (none) to [`MAX_CHOKE`].
    pub choke: u8,
    /// A synthesized drum's filter (none: off).
    pub filter: Option<FilterMode>,
    pub cutoff_hz: f32,
    pub resonance: f32,
}

impl PadSettings {
    /// The settings put into range (a value that is not finite becomes its natural value).
    pub fn clamped(self) -> Self {
        let natural = self.kind.settings();
        let f = |v: f32, lo: f32, hi: f32, d: f32| if v.is_finite() { v.clamp(lo, hi) } else { d };
        Self {
            tune: f(self.tune, -12.0, 12.0, 0.0),
            decay: f(self.decay, 0.2, 4.0, 1.0),
            tone: f(self.tone, 0.0, 1.0, natural.tone),
            attack_ms: f(self.attack_ms, 0.0, 2_000.0, 0.0),
            choke: self.choke.min(MAX_CHOKE),
            cutoff_hz: f(self.cutoff_hz, 20.0, 20_000.0, 8_000.0),
            resonance: f(self.resonance, 0.0, 1.0, 0.0),
            ..self
        }
    }
}

/// The key a pad plays.
pub fn key_of(pad: usize) -> u8 {
    FIRST_KEY + pad.min(PADS - 1) as u8
}

/// The pad a key plays, if it is one of the pads.
pub fn pad_of(key: u8) -> Option<usize> {
    (FIRST_KEY..FIRST_KEY + PADS as u8)
        .contains(&key)
        .then(|| usize::from(key - FIRST_KEY))
}

/// The starting kit: the General MIDI percussion from 36 to 83. The first bank is the drum kit,
/// the other two cymbals and percussion; the few instruments that are not synthesized (whistles,
/// guiro, cuica) are empty pads for samples.
pub fn default_kit() -> [PadSettings; PADS] {
    use PadKind as K;
    // (drum, tune, decay, tone)
    const KIT: [(PadKind, f32, f32, f32); PADS] = [
        (K::Kick, 0.0, 1.0, 0.5),
        (K::Rim, 0.0, 1.0, 0.5),
        (K::Snare, 0.0, 1.0, 0.6),
        (K::Clap, 0.0, 1.0, 0.5),
        (K::Snare, 3.0, 0.7, 0.85),
        (K::Tom, -8.0, 1.0, 0.4),
        (K::ClosedHat, 0.0, 1.0, 0.6),
        (K::Tom, -6.0, 1.0, 0.4),
        (K::ClosedHat, 0.0, 1.6, 0.6),
        (K::Tom, -3.0, 1.0, 0.4),
        (K::OpenHat, 0.0, 1.0, 0.6),
        (K::Tom, 0.0, 1.0, 0.4),
        (K::Tom, 2.0, 1.0, 0.4),
        (K::Cymbal, 0.0, 1.5, 0.6),
        (K::Tom, 5.0, 1.0, 0.4),
        (K::Cymbal, 0.0, 0.6, 0.8),
        // 52: Chinese cymbal, ride bell, tambourine, splash, cowbell, crash 2, vibraslap, ride 2
        (K::Cymbal, -4.0, 0.8, 0.9),
        (K::Cowbell, 7.0, 2.0, 0.8),
        (K::Tambourine, 0.0, 1.0, 0.6),
        (K::Cymbal, 6.0, 0.4, 0.8),
        (K::Cowbell, 0.0, 1.0, 0.5),
        (K::Cymbal, 2.0, 1.3, 0.6),
        (K::Shaker, -5.0, 2.5, 0.3),
        (K::Cymbal, -2.0, 0.8, 0.5),
        // 60: bongos, congas, timbales, agogos
        (K::Conga, 9.0, 0.6, 0.6),
        (K::Conga, 6.0, 0.7, 0.6),
        (K::Conga, 2.0, 0.3, 0.7),
        (K::Conga, 2.0, 1.0, 0.5),
        (K::Conga, -3.0, 1.1, 0.5),
        (K::Tom, 9.0, 0.6, 0.8),
        (K::Tom, 7.0, 0.7, 0.8),
        (K::Cowbell, 10.0, 0.6, 0.6),
        // 68: low agogo, cabasa, maracas, whistles, guiros, claves, woodblocks, cuicas,
        // triangles, shaker, jingle bell
        (K::Cowbell, 5.0, 0.6, 0.6),
        (K::Shaker, 3.0, 0.8, 0.8),
        (K::Shaker, 7.0, 0.4, 0.9),
        (K::Empty, 0.0, 1.0, 0.5),
        (K::Empty, 0.0, 1.0, 0.5),
        (K::Empty, 0.0, 1.0, 0.5),
        (K::Empty, 0.0, 1.0, 0.5),
        (K::Woodblock, 7.0, 0.8, 0.7),
        (K::Woodblock, 2.0, 1.0, 0.5),
        (K::Woodblock, -3.0, 1.0, 0.5),
        (K::Empty, 0.0, 1.0, 0.5),
        (K::Empty, 0.0, 1.0, 0.5),
        (K::Triangle, 0.0, 0.25, 0.6),
        (K::Triangle, 0.0, 1.0, 0.6),
        (K::Shaker, 0.0, 1.0, 0.6),
        (K::Tambourine, 5.0, 0.7, 0.8),
    ];
    KIT.map(|(kind, tune, decay, tone)| {
        let mut s = kind.settings();
        (s.tune, s.decay, s.tone) = (tune, decay, tone);
        // A muted hit chokes the open one (the hi-hats are set by their kind).
        if kind == K::Triangle {
            s.choke = 2;
        }
        s
    })
}
