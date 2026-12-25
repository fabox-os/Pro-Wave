//! The sliders of the samplers' and the drum instruments' settings: what each reads, its range
//! and how it reads, one table for both interfaces.
use super::mapping::Group;
use prowave_engine::drumkit::{MicSettings, PieceSettings};
use prowave_engine::sampler::{EnvSettings, FilterSettings, LfoSettings};

/// A slider of a setting of `T`.
pub struct Row<T> {
    /// The label, not yet translated.
    pub name: &'static str,
    pub at: fn(&mut T) -> &mut f32,
    pub min: f32,
    pub max: f32,
    /// With its leading space, empty for none.
    pub unit: &'static str,
    /// Laid out logarithmically.
    pub log: bool,
}

impl<T: Clone> Row<T> {
    /// The value in `of`.
    pub fn get(&self, of: &T) -> f32 {
        let mut copy = of.clone();
        *(self.at)(&mut copy)
    }
}

macro_rules! row {
    ($name:literal, $($field:ident).+, $min:expr, $max:expr, $unit:literal, $log:literal) => {
        Row {
            name: $name,
            at: |t| &mut t.$($field).+,
            min: $min,
            max: $max,
            unit: $unit,
            log: $log,
        }
    };
}

/// The offsets of a group of zones.
pub const GROUP: [Row<Group>; 4] = [
    row!("Volume", volume_db, -60.0, 12.0, " dB", false),
    row!("Pan", pan, -1.0, 1.0, "", false),
    row!("Tune", tune_cents, -1200.0, 1200.0, " ct", false),
    row!("Cutoff Offset", cutoff_oct, -5.0, 5.0, " oct", false),
];

/// The filter's sliders.
pub const FILTER: [Row<FilterSettings>; 3] = [
    row!("Cutoff", cutoff_hz, 20.0, 20_000.0, " Hz", true),
    row!("Resonance", resonance, 0.0, 1.0, "", false),
    row!("Key Tracking", key_track, 0.0, 1.0, "", false),
];

/// A modulation envelope's.
pub const ENVELOPE: [Row<EnvSettings>; 5] = [
    row!("Attack", attack, 0.0, 10.0, " s", false),
    row!("Hold", hold, 0.0, 10.0, " s", false),
    row!("Decay", decay, 0.0, 10.0, " s", false),
    row!("Sustain", sustain, 0.0, 1.0, "", false),
    row!("Release", release, 0.0, 10.0, " s", false),
];

/// An LFO's.
pub const LFO: [Row<LfoSettings>; 3] = [
    row!("Rate", rate_hz, 0.01, 40.0, " Hz", true),
    row!("Delay", delay, 0.0, 10.0, " s", false),
    row!("Fade", fade, 0.0, 10.0, " s", false),
];

/// A piece of the acoustic kit.
pub const PIECE: [Row<PieceSettings>; 4] = [
    row!("Level", level_db, -60.0, 6.0, " dB", false),
    row!("Pan", pan, -1.0, 1.0, "", false),
    row!("Tune", tune, -6.0, 6.0, " st", false),
    row!("Damping", damping, 0.0, 1.0, "", false),
];

/// The kit's four microphones, as upright sliders.
pub const MICS: [Row<MicSettings>; 4] = [
    row!("Close", close_db, -60.0, 6.0, " dB", false),
    row!("Overheads", overhead_db, -60.0, 6.0, " dB", false),
    row!("Room", room_db, -60.0, 6.0, " dB", false),
    row!("Bleed", bleed_db, -60.0, 6.0, " dB", false),
];

/// The kit's room.
pub const ROOM: [Row<MicSettings>; 2] = [
    row!("Room Size", room_size, 0.0, 1.0, "", false),
    row!("Overhead Height", overhead_height, 0.0, 1.0, "", false),
];

/// The names of the dials the Sampler shows, by dial index, with their units.
pub const DIALS: [(usize, &str, &str); 3] = [
    (prowave_engine::sampler::dial::LEVEL, "Level", " dB"),
    (prowave_engine::sampler::dial::ATTACK, "Attack", " ms"),
    (prowave_engine::sampler::dial::RELEASE, "Release", " ms"),
];
