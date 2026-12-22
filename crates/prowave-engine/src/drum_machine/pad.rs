//! What a pad plays and how: the drum kinds, one pad's settings and the starting kit of 48 pads
//! on the keys 36 to 83 (the General MIDI percussion layout).

use crate::sampler::FilterMode;

/// Pads, and the key of the first one.
pub const PADS: usize = 48;
/// Pads shown together (a bank).
pub const BANK: usize = 16;
pub const FIRST_KEY: u8 = 36;
/// The highest choke group number.
pub const MAX_CHOKE: u8 = 8;
/// Sends of one pad's channel strip.
pub const PAD_SENDS: usize = 2;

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
            PadKind::Sample => (1.0, 0),
            _ => (0.5, 0),
        };
        PadSettings {
            kind: self,
            tune: 0.0,
            decay: 1.0,
            tone,
            level_db: 0.0,
            pan: 0.0,
            choke,
            start: 0.0,
            end: 1.0,
            reverse: false,
            gate: false,
            looped: false,
            loop_start: 0.0,
            loop_end: 1.0,
            attack_ms: 0.0,
            release_ms: 100.0,
            filter: None,
            cutoff_hz: 8_000.0,
            resonance: 0.0,
            mute: false,
            solo: false,
            sends: [PadSend::OFF; PAD_SENDS],
        }
    }
}

/// One send of a pad's channel strip (after the fader).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PadSend {
    /// Bus number from 1; 0 is off.
    pub bus: u16,
    /// 0 to 1, the knob position (see [`crate::send_gain`]).
    pub level: f32,
}

impl PadSend {
    pub const OFF: PadSend = PadSend { bus: 0, level: 0.0 };
}

/// One pad's settings: its drum or sample, the Quick Sampler controls and the channel strip.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PadSettings {
    pub kind: PadKind,
    /// Pitch in semitones, -12 to 12.
    pub tune: f32,
    /// How long it rings, 0.2 to 4 times the natural time. For a sample, the part of it that
    /// plays (1 and up is all of it).
    pub decay: f32,
    /// Brightness, 0 to 1 (the meaning depends on the drum; for a sample, its low pass).
    pub tone: f32,
    /// The strip's fader in dB, -24 to 6.
    pub level_db: f32,
    /// -1 (left) to 1 (right).
    pub pan: f32,
    /// Choke group, 0 (none) to [`MAX_CHOKE`].
    pub choke: u8,
    /// The part of a sample that plays, as fractions of its length.
    pub start: f32,
    pub end: f32,
    /// Play the sample backwards.
    pub reverse: bool,
    /// Stop when the key comes up (Classic) instead of playing to the end (One Shot).
    pub gate: bool,
    /// Loop a part of the sample for as long as the key is held (only with
    /// [`PadSettings::gate`]).
    pub looped: bool,
    /// The loop, as fractions of the sample's length.
    pub loop_start: f32,
    pub loop_end: f32,
    pub attack_ms: f32,
    /// Fade after the key comes up (with [`PadSettings::gate`]).
    pub release_ms: f32,
    /// The strip's filter (none: off).
    pub filter: Option<FilterMode>,
    pub cutoff_hz: f32,
    pub resonance: f32,
    pub mute: bool,
    pub solo: bool,
    pub sends: [PadSend; PAD_SENDS],
}

impl PadSettings {
    /// The settings put into range (a value that is not finite becomes its natural value).
    pub fn clamped(self) -> Self {
        let natural = self.kind.settings();
        let f = |v: f32, lo: f32, hi: f32, d: f32| if v.is_finite() { v.clamp(lo, hi) } else { d };
        let start = f(self.start, 0.0, 1.0, 0.0);
        let mut end = f(self.end, 0.0, 1.0, 1.0);
        if end <= start {
            end = 1.0;
        }
        let loop_start = f(self.loop_start, 0.0, 1.0, 0.0);
        let mut loop_end = f(self.loop_end, 0.0, 1.0, 1.0);
        if loop_end <= loop_start {
            loop_end = 1.0;
        }
        let mut sends = self.sends;
        for s in &mut sends {
            if usize::from(s.bus) > crate::MAX_BUSES {
                s.bus = 0;
            }
            s.level = f(s.level, 0.0, 1.0, 0.0);
        }
        Self {
            tune: f(self.tune, -12.0, 12.0, 0.0),
            decay: f(self.decay, 0.2, 4.0, 1.0),
            tone: f(self.tone, 0.0, 1.0, natural.tone),
            level_db: f(self.level_db, -24.0, 6.0, 0.0),
            pan: f(self.pan, -1.0, 1.0, 0.0),
            choke: self.choke.min(MAX_CHOKE),
            start: if start >= 1.0 { 0.0 } else { start },
            end,
            loop_start: if loop_start >= 1.0 { 0.0 } else { loop_start },
            loop_end,
            attack_ms: f(self.attack_ms, 0.0, 2_000.0, 0.0),
            release_ms: f(self.release_ms, 1.0, 5_000.0, 100.0),
            cutoff_hz: f(self.cutoff_hz, 20.0, 20_000.0, 8_000.0),
            resonance: f(self.resonance, 0.0, 1.0, 0.0),
            sends,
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
