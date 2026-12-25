//! How a project file (and a Sampler patch) keeps the sampled and drum instruments: the Sampler
//! with its zones, filter and modulation, the Quick Sampler, the Drum Machine's pads and the
//! acoustic drum kit. Every struct has serde defaults, so older files keep loading.

use serde::{Deserialize, Serialize};

use crate::InsertDoc;

/// A track's Sampler in a project file: where its sounds come from and its dials.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct SamplerDoc {
    /// `sfz`, `exs`, `audio`, `quick` or `custom` (made in the zone editor).
    pub kind: String,
    /// The instrument or audio file (empty for `custom`).
    pub path: String,
    /// For `audio` and `quick`: the key the sample sounds at, and whether it loops.
    pub root_key: u8,
    pub looped: bool,
    /// The dials (Level, Attack, Release).
    pub params: Vec<f32>,
    /// The name of a `custom` instrument.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub name: String,
    /// Filter, envelope 2, LFOs, modulation matrix and polyphony (none: the defaults).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub settings: Option<SamplerSettingsDoc>,
    /// Groups and zones, when the zone editor changed or made them.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mapping: Option<MappingDoc>,
    /// The Quick Sampler's settings (`quick`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quick: Option<QuickDoc>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct SamplerSettingsDoc {
    pub filter_on: bool,
    pub filter_mode: String,
    pub four_pole: bool,
    pub cutoff_hz: f32,
    pub resonance: f32,
    pub key_track: f32,
    /// Attack, decay, sustain and release of envelope 2 and (when saved) envelope 3, and how
    /// long each holds at the top.
    pub env2: [f32; 4],
    #[serde(skip_serializing_if = "Option::is_none")]
    pub env3: Option<[f32; 4]>,
    pub holds: [f32; 2],
    pub lfos: Vec<LfoDoc>,
    pub matrix: Vec<ModSlotDoc>,
    pub voices: u8,
    pub bend_range: u8,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct LfoDoc {
    pub shape: String,
    pub rate_hz: f32,
    pub delay: f32,
    pub fade: f32,
    pub key_sync: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct ModSlotDoc {
    pub source: String,
    pub via: String,
    pub dest: String,
    pub amount: f32,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct MappingDoc {
    pub groups: Vec<ZoneGroupDoc>,
    pub zones: Vec<ZoneDoc>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct ZoneGroupDoc {
    pub name: String,
    pub volume_db: f32,
    pub pan: f32,
    pub tune_cents: f32,
    pub cutoff_oct: f32,
    pub mute: bool,
}

/// One zone; positions are frames of the sample (an end of 0 is its end).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct ZoneDoc {
    pub path: String,
    pub group: u32,
    pub key_low: u8,
    pub key_high: u8,
    pub vel_low: u8,
    pub vel_high: u8,
    pub root_key: u8,
    pub tune_cents: f32,
    pub pitch_track: bool,
    pub volume_db: f32,
    pub pan: f32,
    /// `none`, `one_shot`, `continuous` or `sustain`.
    pub loop_mode: String,
    pub loop_start: u32,
    pub loop_end: u32,
    pub start: u32,
    pub end: u32,
    pub reverse: bool,
    pub attack: f32,
    pub hold: f32,
    pub decay: f32,
    pub sustain: f32,
    pub release: f32,
    pub seq_length: u8,
    pub seq_position: u8,
    pub choke: u32,
    pub off_by: u32,
    /// A controller's number and range the zone needs to sound (64: the sustain pedal).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cc: Option<[u8; 3]>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct QuickDoc {
    /// `Classic`, `One Shot` or `Slice`.
    pub mode: String,
    pub start: u32,
    pub end: u32,
    pub loop_start: u32,
    pub loop_end: u32,
    pub reverse: bool,
    pub slices: Vec<u32>,
    pub slice_key: u8,
}

/// A track's Drum Machine in a project file: its pads (48; older files have 16).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct DrumsDoc {
    pub pads: Vec<PadDoc>,
}

/// One drum pad in a project file.
///
/// A pad's channel strip is its own track, so the strip fields here (`level_db`, `pan`, `mute`,
/// `solo`, `sends`, `inserts`) are only written in a library patch, which holds one track, and
/// read when a file has no track for the pad. The playback fields (`start` to `release_ms`) are
/// from files made before a pad's sound was a Quick Sampler (`sampler`).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct PadDoc {
    /// The drum: `Kick`, `Snare`, `Sample`…
    pub kind: String,
    pub tune: f32,
    pub decay: f32,
    pub tone: f32,
    pub level_db: f32,
    pub pan: f32,
    pub choke: u8,
    /// The sample file of a `Sample` pad.
    pub sample: Option<String>,
    /// The part of the sample that plays, as fractions of its length.
    pub start: f32,
    pub end: f32,
    pub reverse: bool,
    pub gate: bool,
    /// Loop `loop_start..loop_end` (fractions of the sample) while a gated pad's key is held.
    pub looped: bool,
    pub loop_start: f32,
    pub loop_end: f32,
    pub attack_ms: f32,
    pub release_ms: f32,
    /// The strip's filter: empty (off), `Low Pass`, `High Pass` or `Band Pass`.
    pub filter: String,
    pub cutoff_hz: f32,
    pub resonance: f32,
    pub mute: bool,
    pub solo: bool,
    pub sends: Vec<PadSendDoc>,
    /// The strip's insert effects.
    pub inserts: Vec<InsertDoc>,
    /// A `Sample` pad's Quick Sampler.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sampler: Option<Box<SamplerDoc>>,
}

impl Default for PadDoc {
    fn default() -> Self {
        Self {
            kind: String::new(),
            tune: 0.0,
            decay: 1.0,
            tone: 0.5,
            level_db: 0.0,
            pan: 0.0,
            choke: 0,
            sample: None,
            start: 0.0,
            end: 1.0,
            reverse: false,
            gate: false,
            looped: false,
            loop_start: 0.0,
            loop_end: 1.0,
            attack_ms: 0.0,
            release_ms: 100.0,
            filter: String::new(),
            cutoff_hz: 8_000.0,
            resonance: 0.0,
            mute: false,
            solo: false,
            sends: Vec::new(),
            inserts: Vec::new(),
            sampler: None,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct PadSendDoc {
    /// Bus from 1; 0 is off.
    pub bus: u16,
    pub level: f32,
}

/// A track's acoustic drum kit (Drum Kit Designer).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct KitDoc {
    /// Kick, snare, hi-hat, high, mid and floor toms, crash, ride.
    pub pieces: Vec<PieceDoc>,
    pub close_db: f32,
    pub overhead_db: f32,
    pub room_db: f32,
    pub bleed_db: f32,
    pub room_size: f32,
    pub overhead_height: f32,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct PieceDoc {
    pub model: u8,
    pub level_db: f32,
    pub pan: f32,
    pub tune: f32,
    pub damping: f32,
    pub mute: bool,
}
