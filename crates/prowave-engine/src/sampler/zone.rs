//! One playable zone of the Sampler: a sample and what selects and shapes it.

use std::sync::Arc;

use crate::sample_file::SampleData;

/// How a zone's sample loops.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LoopMode {
    /// Play to the end; the key's release fades it.
    #[default]
    NoLoop,
    /// Play to the end whatever the key does.
    OneShot,
    /// Loop for as long as the note sounds.
    Continuous,
    /// Loop while the key is held; after that play on to the end.
    Sustain,
}

/// A controller's range a zone needs to sound (Logic: a group's "Enable by Control"; 64 is the
/// sustain pedal).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CcRange {
    pub number: u8,
    pub low: u8,
    pub high: u8,
}

/// One playable zone: a sample and what selects and shapes it.
#[derive(Clone, Debug)]
pub struct Zone {
    pub sample: Arc<SampleData>,
    pub key_low: u8,
    pub key_high: u8,
    pub vel_low: u8,
    pub vel_high: u8,
    /// The key the sample was recorded at.
    pub root_key: u8,
    /// Tuning in cents, transposition included.
    pub tune_cents: f32,
    /// Whether the note's key changes the pitch (a drum zone that plays one pitch on every key
    /// of its range does not).
    pub pitch_track: bool,
    pub volume_db: f32,
    /// -1 (left) to 1 (right).
    pub pan: f32,
    pub loop_mode: LoopMode,
    /// Loop bounds in frames (`loop_end` is exclusive); an empty or bad loop is no loop.
    pub loop_start: usize,
    pub loop_end: usize,
    /// The part of the sample that plays, in frames (`end` is exclusive).
    pub start: usize,
    pub end: usize,
    /// Envelope times in seconds, and the sustain level 0 to 1.
    pub attack: f32,
    pub hold: f32,
    pub decay: f32,
    pub sustain: f32,
    pub release: f32,
    /// Round robin: plays on turn `seq_position` (1 to `seq_length`).
    pub seq_length: u8,
    pub seq_position: u8,
    /// Choke groups: starting this zone cuts the zones that are `off_by` its `group`.
    pub group: u32,
    pub off_by: u32,
    /// Added to the filter's cutoff for this zone, in octaves (the group's filter offset).
    pub cutoff_oct: f32,
    /// Only sounds when the controller is in this range as the note starts.
    pub cc: Option<CcRange>,
}

impl Zone {
    /// A zone that plays all of `sample` on every key and velocity, rooted at middle C, with no
    /// loop and a plain envelope.
    pub fn new(sample: Arc<SampleData>) -> Self {
        let len = sample.frames.len();
        Self {
            sample,
            key_low: 0,
            key_high: 127,
            vel_low: 0,
            vel_high: 127,
            root_key: 60,
            tune_cents: 0.0,
            pitch_track: true,
            volume_db: 0.0,
            pan: 0.0,
            loop_mode: LoopMode::NoLoop,
            loop_start: 0,
            loop_end: len,
            start: 0,
            end: len,
            attack: 0.0,
            hold: 0.0,
            decay: 0.0,
            sustain: 1.0,
            release: 0.0,
            seq_length: 1,
            seq_position: 1,
            group: 0,
            off_by: 0,
            cutoff_oct: 0.0,
            cc: None,
        }
    }

    /// Whether the zone answers a note at `key` and `vel`.
    pub fn plays(&self, key: u8, vel: u8) -> bool {
        (self.key_low..=self.key_high).contains(&key)
            && (self.vel_low..=self.vel_high).contains(&vel)
    }
}
