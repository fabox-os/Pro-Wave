//! The Sampler's instrument-wide settings: the filter, the two modulation envelopes, the three
//! LFOs, the ten-slot modulation matrix, polyphony and the pitch-bend range. Plain data that
//! moves into a playing instrument without allocating.

/// Modulation matrix slots.
pub const SLOTS: usize = 10;
/// LFOs.
pub const LFOS: usize = 3;
/// Notes that can sound at once.
pub const VOICES: usize = 32;

/// Which part of the spectrum the filter keeps.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FilterMode {
    #[default]
    LowPass,
    HighPass,
    BandPass,
}

/// The wave an LFO draws.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LfoShape {
    #[default]
    Sine,
    Triangle,
    SawUp,
    SawDown,
    Square,
    /// A new random value each cycle (sample and hold).
    Random,
}

/// Where a modulation comes from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ModSource {
    #[default]
    None,
    Lfo1,
    Lfo2,
    Lfo3,
    Env2,
    Env3,
    AmpEnv,
    Velocity,
    /// The note's key, zero at middle C.
    Key,
    ModWheel,
    PitchBend,
    /// A random value picked when the note starts.
    Random,
}

/// What a modulation moves.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ModDest {
    #[default]
    None,
    Pitch,
    Cutoff,
    Resonance,
    Volume,
    Pan,
    Lfo1Rate,
    Lfo2Rate,
    Lfo3Rate,
    SampleStart,
}

macro_rules! named {
    ($ty:ident, $($variant:ident => $name:literal),+ $(,)?) => {
        impl $ty {
            /// Every value, in menu order.
            pub const ALL: &'static [$ty] = &[$($ty::$variant),+];

            /// The name shown and saved.
            pub fn name(self) -> &'static str {
                match self {
                    $($ty::$variant => $name),+
                }
            }

            /// The value with this saved name.
            pub fn from_name(name: &str) -> Option<$ty> {
                $ty::ALL.iter().copied().find(|v| v.name() == name)
            }
        }
    };
}

named!(FilterMode, LowPass => "Low Pass", HighPass => "High Pass", BandPass => "Band Pass");
named!(LfoShape, Sine => "Sine", Triangle => "Triangle", SawUp => "Saw Up",
    SawDown => "Saw Down", Square => "Square", Random => "Random");
named!(ModSource, None => "None", Lfo1 => "LFO 1", Lfo2 => "LFO 2", Lfo3 => "LFO 3",
    Env2 => "Envelope 2", Env3 => "Envelope 3",
    AmpEnv => "Amp Envelope", Velocity => "Velocity", Key => "Key Position",
    ModWheel => "Mod Wheel", PitchBend => "Pitch Bend", Random => "Random");
named!(ModDest, None => "None", Pitch => "Pitch", Cutoff => "Filter Cutoff",
    Resonance => "Filter Resonance", Volume => "Volume", Pan => "Pan", Lfo1Rate => "LFO 1 Rate",
    Lfo2Rate => "LFO 2 Rate", Lfo3Rate => "LFO 3 Rate", SampleStart => "Sample Start");

impl ModDest {
    /// What an amount of 1 means, and the unit (the engine scales by this).
    pub fn scale(self) -> (f32, &'static str) {
        match self {
            ModDest::None => (0.0, ""),
            ModDest::Pitch => (24.0, "st"),
            ModDest::Cutoff => (6.0, "oct"),
            ModDest::Resonance => (1.0, ""),
            ModDest::Volume => (24.0, "dB"),
            ModDest::Pan => (1.0, ""),
            ModDest::Lfo1Rate | ModDest::Lfo2Rate | ModDest::Lfo3Rate => (4.0, "oct"),
            ModDest::SampleStart => (50.0, "%"),
        }
    }
}

/// The filter every voice goes through.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FilterSettings {
    pub on: bool,
    pub mode: FilterMode,
    /// 24 dB per octave instead of 12.
    pub four_pole: bool,
    /// Cutoff in Hz, 20 to 20000.
    pub cutoff_hz: f32,
    /// 0 to 1.
    pub resonance: f32,
    /// How far the cutoff follows the key: 0 (not) to 1 (an octave per octave).
    pub key_track: f32,
}

/// An envelope's times in seconds and its sustain level.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EnvSettings {
    pub attack: f32,
    /// How long it stays at the top before it decays.
    pub hold: f32,
    pub decay: f32,
    pub sustain: f32,
    pub release: f32,
}

/// One LFO.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LfoSettings {
    pub shape: LfoShape,
    /// Cycles per second, 0.01 to 40.
    pub rate_hz: f32,
    /// Seconds after the note before the LFO starts to act.
    pub delay: f32,
    /// Seconds it then takes to reach full depth.
    pub fade: f32,
    /// Restart the wave at every note (otherwise it runs freely).
    pub key_sync: bool,
}

/// One row of the modulation matrix.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ModSlot {
    pub source: ModSource,
    /// Scales the amount: None is full.
    pub via: ModSource,
    pub dest: ModDest,
    /// -1 to 1, scaled by [`ModDest::scale`].
    pub amount: f32,
}

/// All of the instrument-wide settings.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SamplerSettings {
    pub filter: FilterSettings,
    pub env2: EnvSettings,
    pub env3: EnvSettings,
    pub lfos: [LfoSettings; LFOS],
    pub matrix: [ModSlot; SLOTS],
    /// The most notes sounding at once, 1 to [`VOICES`].
    pub voices: u8,
    /// Pitch-bend range in semitones, 0 to 24.
    pub bend_range: u8,
}

impl Default for SamplerSettings {
    fn default() -> Self {
        let lfo = LfoSettings {
            shape: LfoShape::Sine,
            rate_hz: 5.0,
            delay: 0.0,
            fade: 0.0,
            key_sync: false,
        };
        let env = EnvSettings {
            attack: 0.0,
            hold: 0.0,
            decay: 0.5,
            sustain: 0.0,
            release: 0.3,
        };
        Self {
            filter: FilterSettings {
                on: false,
                mode: FilterMode::LowPass,
                four_pole: false,
                cutoff_hz: 20_000.0,
                resonance: 0.0,
                key_track: 0.0,
            },
            env2: env,
            env3: env,
            lfos: [lfo, lfo, lfo],
            matrix: [ModSlot::default(); SLOTS],
            voices: VOICES as u8,
            bend_range: 2,
        }
    }
}

fn range(v: f32, lo: f32, hi: f32, default: f32) -> f32 {
    if v.is_finite() {
        v.clamp(lo, hi)
    } else {
        default
    }
}

impl SamplerSettings {
    /// The settings put into range (a value that is not finite becomes its default).
    pub fn clamped(mut self) -> Self {
        let d = Self::default();
        let f = &mut self.filter;
        f.cutoff_hz = range(f.cutoff_hz, 20.0, 20_000.0, d.filter.cutoff_hz);
        f.resonance = range(f.resonance, 0.0, 1.0, 0.0);
        f.key_track = range(f.key_track, 0.0, 1.0, 0.0);
        for e in [&mut self.env2, &mut self.env3] {
            e.attack = range(e.attack, 0.0, 30.0, d.env2.attack);
            e.hold = range(e.hold, 0.0, 30.0, d.env2.hold);
            e.decay = range(e.decay, 0.0, 30.0, d.env2.decay);
            e.sustain = range(e.sustain, 0.0, 1.0, d.env2.sustain);
            e.release = range(e.release, 0.0, 30.0, d.env2.release);
        }
        for l in &mut self.lfos {
            l.rate_hz = range(l.rate_hz, 0.01, 40.0, 5.0);
            l.delay = range(l.delay, 0.0, 10.0, 0.0);
            l.fade = range(l.fade, 0.0, 10.0, 0.0);
        }
        for m in &mut self.matrix {
            m.amount = range(m.amount, -1.0, 1.0, 0.0);
        }
        self.voices = self.voices.clamp(1, VOICES as u8);
        self.bend_range = self.bend_range.min(24);
        self
    }
}
