//! ProWave project file (`.prowave`), Logic Pro equivalent: the `.logicx` project package.
//!
//! A `.prowave` file is a zip archive:
//!
//! ```text
//! project.json      the arrangement (tracks, regions, notes, mixer, transport), see ProjectDoc
//! media/…           audio files used by audio regions, copied in when the project is saved
//! ```
//!
//! The roadmap mentions rkyv for `project.json`; this first version uses plain JSON (serde) so
//! the file stays human-readable and diffable. Every struct uses `#[serde(default)]`, so older
//! files keep loading when fields are added; files from a newer format version are rejected.
use serde::{Deserialize, Serialize};
use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

pub mod dawproject;

/// Bumped when the document changes in a way older readers cannot handle.
/// Highest native archive format this build opens. Version 2 protects project alternatives
/// and CLAP instrument identity from being silently discarded by older version-1 readers.
pub const FORMAT_VERSION: u32 = 2;
const BASE_FORMAT_VERSION: u32 = 1;
pub const PROJECT_JSON: &str = "project.json";
pub const MEDIA_DIR: &str = "media/";
pub const EXTENSION: &str = "prowave";
/// Largest `project.json` accepted when loading (guards against zip bombs).
pub const MAX_JSON_BYTES: u64 = 64 << 20;
/// Most media data extracted from one project (guards against zip bombs filling the disk).
pub const MAX_MEDIA_BYTES: u64 = 16 << 30;

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum TrackKindDoc {
    #[default]
    Instrument,
    Audio,
    Drummer,
    Bus,
    Output,
    /// Auxiliary channel strip: receives from a bus, has no regions.
    Aux,
    /// Folder (track stack): groups the tracks nested under it, has no sound of its own.
    Folder,
    /// VCA: a fader (with Mute and Solo) that moves the level of the tracks assigned to it.
    Vca,
    /// External MIDI: plays its notes on a MIDI port and channel instead of in the app.
    ExternalMidi,
    /// Aria: a sung line (notes and words, sung by the voice engine).
    Aria,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Default)]
#[serde(default)]
pub struct NoteDoc {
    /// Beats from the region start.
    pub start: f32,
    pub len: f32,
    pub pitch: u8,
    pub vel: u8,
}

/// One take of a take folder.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct TakeDoc {
    pub notes: Vec<NoteDoc>,
    pub controls: Vec<ControlDoc>,
}

/// A stretch of a take folder that plays one take.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Default)]
#[serde(default)]
pub struct CompDoc {
    /// Beats from the region start.
    pub start: f32,
    pub end: f32,
    pub take: u32,
}

/// A MIDI controller event (the sustain pedal is controller 64).
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Default)]
#[serde(default)]
pub struct ControlDoc {
    /// Beats from the region start.
    pub start: f32,
    pub num: u8,
    /// 0-127, or 0-16383 for pitch bend (see `Control::val` in the app).
    pub val: u16,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct RegionDoc {
    pub name: String,
    pub start_bar: f32,
    pub len_bars: f32,
    pub notes: Vec<NoteDoc>,
    /// Controller events recorded with the notes (older files have none).
    pub controls: Vec<ControlDoc>,
    /// A take folder's takes and comp (empty for ordinary regions). `notes` and `controls`
    /// then hold what the comp plays.
    pub takes: Vec<TakeDoc>,
    pub comp: Vec<CompDoc>,
    /// Path inside the archive (`media/…`) for audio regions.
    pub audio: Option<String>,
    /// Audio regions: where the sound starts in that file, in the file's own frames, and how
    /// many frames it plays (none: to the end). Older files have neither: the whole file.
    pub audio_start: u64,
    pub audio_frames: Option<u64>,
    pub mute: bool,
    /// Playback quantize grid in beats.
    pub quantize: Option<f32>,
    pub transpose: i8,
    pub velocity: i8,
    /// Audio regions: gain in dB, fades in quarter-note beats, fade curve ("linear",
    /// "s_curve", anything else = equal power), reverse.
    pub gain_db: f32,
    pub fade_in: f32,
    pub fade_out: f32,
    pub fade_curve: String,
    pub reverse: bool,
    /// Crossfade with the audio region it overlaps (Drag: X-Fade): this region fades in over
    /// the overlap while the earlier one fades out.
    pub crossfade: bool,
    /// The region's own colour, red green blue (absent: its track's colour).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<[u8; 3]>,

    /// Eddy: how many quarter notes the region repeats for after its end (0: no loop).
    pub loop_beats: f32,

    /// A Pattern region: the steps that make its `notes`.
    pub pattern: Option<PatternDoc>,
    /// A Drummer region: the settings that make its `notes`.
    pub drummer: Option<DrummerDoc>,
    /// Flex Time and Flex Pitch edits of an audio region (`audio` is then the recording).
    pub flex: Option<FlexDoc>,
    /// A region of an Aria track: the words and the voice that sing its notes.
    pub aria: Option<AriaDoc>,
}

/// The words and the voice of a region of an Aria track (the sound is made again from them
/// when the project opens).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct AriaDoc {
    pub lyrics: String,
    pub female: f32,
    pub child: f32,
    pub vibrato_depth: f32,
    pub vibrato_rate: f32,
    pub breathiness: f32,
    pub brightness: f32,
    pub ring: f32,
}

/// The Flex edit of an audio region.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct FlexDoc {
    /// "Slicing", "Rhythmic", "Monophonic", "Polyphonic", "Speed" or "Tempophone".
    pub mode: String,
    /// Flex markers: [seconds into the recording, seconds from the region's start].
    pub markers: Vec<[f64; 2]>,
    /// Flex Pitch: [start, end] (seconds from the region's start) and semitones.
    pub pitch: Vec<FlexPitchDoc>,
    /// Flex Pitch note gain: source seconds and dB, so gain follows later Flex Time edits.
    pub gain: Vec<FlexGainDoc>,
    /// Flex Pitch keeps the formants of a voice in place (older files: off, the formants
    /// move with the pitch).
    pub keep_formants: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct FlexPitchDoc {
    pub start: f64,
    pub end: f64,
    pub semitones: f32,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct FlexGainDoc {
    pub start: f64,
    pub end: f64,
    pub db: f32,
}

/// The steps of a Pattern region.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct PatternDoc {
    /// Steps in one run of the pattern (1-64).
    pub steps: usize,
    /// Length of a step: "1/4", "1/8", "1/16", "1/32", "1/8T" or "1/16T".
    pub rate: String,
    /// Fraction of a step every second step is pushed back (0-0.5).
    pub swing: f32,
    /// Fraction of a step a note lasts (0.05-1).
    pub gate: f32,
    pub rows: Vec<PatternRowDoc>,
    /// "forward", "backward", "ping_pong" or "random".
    pub direction: String,
    pub seed: u32,
}

impl Default for PatternDoc {
    fn default() -> Self {
        Self {
            steps: 16,
            rate: "1/16".into(),
            swing: 0.0,
            gate: 0.9,
            rows: Vec::new(),
            direction: "forward".into(),
            seed: 1,
        }
    }
}

/// A pitch of a pattern and the velocity of each of its steps (0 = off).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct PatternRowDoc {
    pub pitch: u8,
    pub steps: Vec<u8>,
    /// Chance (percent) each step plays; empty when every step always plays.
    pub chance: Vec<u8>,
    /// Which steps are tied to the one before; empty when none is.
    pub tie: Vec<bool>,
    /// How many times each step repeats; empty when none does.
    pub repeat: Vec<u8>,
}

/// The settings of a Drummer region.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct DrummerDoc {
    /// "rock", "pop", "funk", "jazz", "hip_hop" or "electronic".
    pub style: String,
    pub complexity: u8,
    pub loudness: u8,
    pub swing: u8,
    pub fills: u8,
    /// The kit pieces that play, one bit each: kick, snare, hi-hat, toms, cymbals, percussion.
    pub parts: u8,
    pub seed: u32,
}

impl Default for DrummerDoc {
    fn default() -> Self {
        Self {
            style: "rock".into(),
            complexity: 50,
            loudness: 60,
            swing: 0,
            fills: 30,
            parts: 63,
            seed: 1,
        }
    }
}

/// A normalized target of a Smart Control. The original primary target remains flat in
/// SmartControlDoc so projects written before multi-target mapping still open unchanged.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct SmartControlTargetDoc {
    pub target: String,
    pub slot: u8,
    pub param: u8,
    pub signature: String,
    pub min: f32,
    pub max: f32,
}

impl SmartControlTargetDoc {
    pub fn valid(&self) -> bool {
        matches!(
            self.target.as_str(),
            "volume" | "pan" | "fx" | "send" | "instrument"
        ) && self.signature.len() <= 256
            && (0.0..=1.0).contains(&self.min)
            && (0.0..=1.0).contains(&self.max)
            && (self.max - self.min).abs() >= 0.001
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct SmartControlDoc {
    pub name: String,
    /// volume, pan, fx, or send
    pub target: String,
    pub slot: u8,
    pub param: u8,
    /// Native effect name or send bus, preventing stale mappings.
    pub signature: String,
    pub min: f32,
    pub max: f32,
    /// A learned ordinary MIDI controller number, absent in older documents.
    #[serde(default)]
    pub midi_cc: Option<u8>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub additional_targets: Vec<SmartControlTargetDoc>,
}

impl SmartControlDoc {
    pub const MAX_TARGETS: usize = 8;

    pub fn primary(&self) -> SmartControlTargetDoc {
        SmartControlTargetDoc {
            target: self.target.clone(),
            slot: self.slot,
            param: self.param,
            signature: self.signature.clone(),
            min: self.min,
            max: self.max,
        }
    }

    pub fn set_primary(&mut self, t: SmartControlTargetDoc) {
        self.target = t.target;
        self.slot = t.slot;
        self.param = t.param;
        self.signature = t.signature;
        self.min = t.min;
        self.max = t.max;
    }

    /// Edit every mapping on effect moves, retaining the control/CC if another target survives.
    pub fn edit_targets(
        &mut self,
        mut edit: impl FnMut(&mut SmartControlTargetDoc) -> bool,
    ) -> bool {
        let mut primary = self.primary();
        let keep = edit(&mut primary);
        self.additional_targets.retain_mut(edit);
        if keep {
            self.set_primary(primary);
        } else if !self.additional_targets.is_empty() {
            let promoted = self.additional_targets.remove(0);
            self.set_primary(promoted);
        } else {
            return false;
        }
        true
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct TrackDoc {
    pub name: String,
    pub kind: TrackKindDoc,
    pub color: [u8; 3],
    pub mute: bool,
    pub solo: bool,
    /// Solo Safe: the track keeps playing while other tracks are soloed.
    pub solo_safe: bool,
    pub volume_db: f32,
    pub pan: f32,
    pub inserts: Vec<String>,
    pub instrument: Option<String>,
    /// A native VST3 instrument class reference, not a bundled executable or approval to load it.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "read_vst3_instrument"
    )]
    pub vst3_instrument: Option<Vst3InstrumentDoc>,
    /// Library category of the loaded patch.
    pub category: Option<String>,
    pub transpose: i8,
    pub velocity: i8,
    pub key_limit: (u8, u8),
    pub vel_limit: (u8, u8),
    pub send_bus: Option<u16>,
    pub send_level: f32,
    pub send_pre: bool,
    /// The effects of the channel strip, first to last (`inserts` has their names for older
    /// versions of the program).
    pub fx: Vec<InsertDoc>,
    /// All sends of the strip (the first is also in `send_bus`, `send_level` and `send_pre`).
    pub sends: Vec<SendDoc>,
    /// Automation: "Off", "Read", "Touch", "Latch" or "Write", and the points (beat, value)
    /// of the fader (dB) and pan lanes.
    pub auto_mode: String,
    /// Points as [beat, value, curve].
    pub auto_volume: Vec<[f64; 3]>,
    /// Independent Read-mode volume automation offset, in dB.
    #[serde(default)]
    pub auto_volume_trim_db: f32,
    pub auto_pan: Vec<[f64; 3]>,
    /// The lanes of the effect parameters; a point's value is a position 0..=1 along the
    /// parameter's range.
    pub auto_fx: Vec<AutoFxDoc>,
    /// The lanes of the send levels; a point's value is a knob position 0..=1.
    pub auto_send: Vec<AutoSendDoc>,
    pub auto_instrument: Vec<AutoInstrumentDoc>,
    /// User-defined Smart Controls, normalized target ranges. Empty in older projects.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub smart_controls: Vec<SmartControlDoc>,
    /// The mix group of the track (index into `ProjectDoc::groups`).
    pub group: Option<usize>,
    /// Individual track height (factor of the global track zoom).
    pub height: f32,
    /// Folder nesting level, 0 at the top. A track belongs to the closest `Folder` track above
    /// it that has a lower level (files from before folders load with 0, i.e. no nesting).
    pub indent: u8,
    /// A `Folder` track whose tracks are hidden in the Tracks area.
    pub folded: bool,
    /// An Aux strip that is the parent of a Summing Stack (its children send to its bus). Files
    /// from before Summing Stacks have none.
    pub summing_stack: bool,
    /// The `Vca` track (its index in `tracks`) that controls this track's level.
    pub vca: Option<usize>,
    /// External MIDI tracks: the MIDI output port (by name) and the channel, 1-16.
    pub midi_port: Option<String>,
    pub midi_channel: u8,
    /// External MIDI: the program and bank sent when the track is routed (absent: none).
    pub midi_program: Option<u8>,
    pub midi_bank: Option<u16>,
    /// SoundFont instrument: the `.sf2` file (its path) and the preset's bank and program.
    pub soundfont: Option<String>,
    pub soundfont_bank: u16,
    pub soundfont_program: u8,
    /// The Sampler the track plays (none: not a Sampler).
    pub sampler: Option<SamplerDoc>,
    /// The dials of an Electric Piano the track plays (none: not an Electric Piano).
    pub epiano: Option<Vec<f32>>,
    /// Editable native tonewheel-style organ; missing in earlier projects.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "read_organ"
    )]
    pub organ: Option<OrganDoc>,
    /// Editable native two-oscillator synth, absent for fixed library patches.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "read_synth"
    )]
    pub synth: Option<SynthDoc>,
    /// The Drum Machine the track plays (none: not a Drum Machine).
    pub drums: Option<DrumsDoc>,
    /// The Deepwater sub bass the track plays (none: not Deepwater).
    pub deepwater: Option<DeepwaterDoc>,
    /// The icon the user picked (`IconKind::name`); absent or unknown names give the automatic one.
    pub icon: Option<String>,
    /// Audio tracks: the first input channel they record (0 is Input 1), and whether they
    /// record it and the next one as a stereo pair.
    pub input: u16,
    pub input_stereo: bool,
    /// The bus the track plays into; 0 is Stereo Out.
    pub output: u16,
    /// The bus an Aux track was made to listen to; 0 is the bus of its rank among the Aux
    /// tracks.
    pub aux_bus: u16,
    /// MIDI FX, first to last.
    pub midi_fx: Vec<MidiFxDoc>,
    /// The Groove Track, and the tracks that follow it.
    pub groove: bool,
    pub follow_groove: bool,
    pub regions: Vec<RegionDoc>,
    /// Independent per-track region playlists; only the active one plays.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub active_playlist: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub playlists: Vec<TrackPlaylistDoc>,
}

/// An inactive playlist of native MIDI/audio regions on a track.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct TrackPlaylistDoc {
    pub name: String,
    pub regions: Vec<RegionDoc>,
}

/// One effect of a channel strip: its kind ("Channel EQ", "Compressor", "Space D", "Tape Delay",
/// "Chorus", "Phaser", "Overdrive" or "Filter"), whether it is bypassed and its settings.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct InsertDoc {
    pub kind: String,
    pub bypass: bool,
    pub params: Vec<f32>,
    /// A Space Designer's impulse-response file (its path), when it plays one.
    pub ir_file: Option<String>,
    /// A hosted plug-in (LADSPA, CLAP, VST3, Audio Unit) instead of one of Pro Wave's effects;
    /// `kind` is then its name. A LADSPA effect's settings are the insert's `params`; the other
    /// formats keep theirs in `PluginDoc::state`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plugin: Option<PluginDoc>,
}

/// A hosted plug-in in an effect slot: which one, and for most formats its own state.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, Default)]
#[serde(default)]
pub struct PluginDoc {
    /// "LADSPA", "CLAP", "VST3" or "Audio Unit".
    pub format: String,
    /// What names the plug-in in its format: a CLAP id, a VST3 class id, an Audio Unit's codes
    /// (empty for LADSPA, which uses `label` and `unique_id`).
    pub id: String,
    pub name: String,
    pub vendor: String,
    /// The plug-in's file when it was saved (empty for an Audio Unit); another computer may
    /// have it elsewhere, so `format` and `id` are what find it.
    pub path: String,
    /// The plug-in's state as it gave it, in hexadecimal (empty: none).
    pub state: String,
    /// LADSPA: the library file when the project was saved (on another machine the file name
    /// is looked for in the plug-in folders), and which plug-in in it.
    pub library: String,
    pub label: String,
    pub unique_id: u64,
}

/// Stable VST3 instrument identity only. Project files never carry executable binaries or the
/// local user's approval to run them. The application validates against its local allowlist.
pub fn default_vst3_format() -> String {
    "vst3".into()
}
fn is_default_vst3_format(s: &str) -> bool {
    s == "vst3"
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(default)]
pub struct Vst3InstrumentDoc {
    /// Retain the historical field name for compatibility; the actual native format is explicit.
    #[serde(
        default = "default_vst3_format",
        skip_serializing_if = "is_default_vst3_format"
    )]
    pub format: String,
    /// Original absolute plug-in path, retained even on another OS or if the file is absent.
    pub path: String,
    /// Steinberg 128-bit class ID, represented by 32 hexadecimal characters.
    pub class_id: String,
    /// Display name, never used to decide executable identity.
    pub name: String,
    /// Bounded opaque component/controller state in hexadecimal, never executable.
    pub state_hex: String,
    /// Live parameter overrides: (parameter index, normalized value in millionths).
    pub parameters: Vec<(u32, u32)>,
    pub parameter_info: Vec<(String, u32)>,
}

impl Default for Vst3InstrumentDoc {
    fn default() -> Self {
        Self {
            format: default_vst3_format(),
            path: String::new(),
            class_id: String::new(),
            name: String::new(),
            state_hex: String::new(),
            parameters: Vec::new(),
            parameter_info: Vec::new(),
        }
    }
}

impl Vst3InstrumentDoc {
    pub fn valid_class_id(format: &str, id: &str) -> bool {
        match format {
            "vst3" => id.len() == 32 && id.bytes().all(|c| c.is_ascii_hexdigit()),
            "clap" => {
                !id.is_empty()
                    && id.len() <= 512
                    && id.trim() == id
                    && !id.chars().any(char::is_control)
            }
            _ => false,
        }
    }

    pub const MAX_STATE_BYTES: usize = 256 * 1024;
    /// Bound opaque state before decoding or passing data to a user-approved plug-in.
    pub fn valid_state_hex(state: &str) -> bool {
        state.len() <= Self::MAX_STATE_BYTES * 2
            && state.len().is_multiple_of(2)
            && state.bytes().all(|b| b.is_ascii_hexdigit())
    }

    /// Lexical validation only: never open, resolve, canonicalize or inspect a plug-in from a
    /// project document. Accept both Unix and Windows absolute paths for portable recovery.
    pub fn valid_identity(&self) -> bool {
        let path = &self.path;
        let b = path.as_bytes();
        let absolute = path.starts_with('/')
            || path.starts_with("\\")
            || (b.len() > 3
                && b[0].is_ascii_alphabetic()
                && b[1] == b':'
                && matches!(b[2], b'/' | b'\\'));
        absolute
            && !path.is_empty()
            && path.len() <= 4096
            && !path.chars().any(char::is_control)
            && !path.trim_end_matches(['/', '\\']).is_empty()
            && !path
                .split(['/', '\\'])
                .any(|component| component == "." || component == "..")
            && Self::valid_class_id(&self.format, &self.class_id)
            && (self.format != "clap"
                || path
                    .to_ascii_lowercase()
                    .trim_end_matches(['/', '\\'])
                    .ends_with(".clap"))
    }

    /// A bounded, printable display label. Losing a malformed display name need not lose
    /// the stable plug-in identity needed to recover an instrument.
    pub fn display_name(&self) -> String {
        if !self.name.trim().is_empty()
            && self.name.len() <= 512
            && !self.name.chars().any(char::is_control)
        {
            self.name.clone()
        } else {
            self.path
                .trim_end_matches(['/', '\\'])
                .rsplit(['/', '\\'])
                .next()
                .filter(|s| !s.is_empty() && s.len() <= 512 && !s.chars().any(char::is_control))
                .unwrap_or("VST3 Instrument")
                .to_owned()
        }
    }
}

/// A malformed optional extension must not prevent the rest of a valid older project loading.
fn read_vst3_instrument<'de, D>(d: D) -> Result<Option<Vst3InstrumentDoc>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = serde_json::Value::deserialize(d)?;
    Ok(serde_json::from_value(value).unwrap_or(None))
}

/// Native drawbar organ controls; no external samples or plug-in are required.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(default)]
pub struct OrganDoc {
    pub drawbars: [u8; 9],
    pub percussion: u8,
    pub percussion_decay: f32,
    pub percussion_level: f32,
    pub key_click: f32,
    pub leslie: u8,
    pub leslie_depth: f32,
    pub vibrato_hz: f32,
    pub vibrato_cents: f32,
}
impl Default for OrganDoc {
    fn default() -> Self {
        Self {
            drawbars: [8, 8, 8, 0, 0, 0, 0, 0, 0],
            percussion: 3,
            percussion_decay: 0.5,
            percussion_level: 0.4,
            key_click: 0.25,
            leslie: 1,
            leslie_depth: 0.5,
            vibrato_hz: 5.5,
            vibrato_cents: 0.,
        }
    }
}
impl OrganDoc {
    pub fn sanitized(mut self) -> Self {
        let d = Self::default();
        let finite = |v: f32, fallback: f32, min: f32, max: f32| {
            if v.is_finite() {
                v.clamp(min, max)
            } else {
                fallback
            }
        };
        self.drawbars = self.drawbars.map(|v| v.min(8));
        if !matches!(self.percussion, 0 | 2 | 3) {
            self.percussion = 0;
        }
        self.percussion_decay = finite(self.percussion_decay, d.percussion_decay, 0.02, 2.);
        self.percussion_level = finite(self.percussion_level, d.percussion_level, 0., 1.);
        self.key_click = finite(self.key_click, d.key_click, 0., 1.);
        self.leslie = self.leslie.min(2);
        self.leslie_depth = finite(self.leslie_depth, d.leslie_depth, 0., 1.);
        self.vibrato_hz = finite(self.vibrato_hz, d.vibrato_hz, 0.1, 12.);
        self.vibrato_cents = finite(self.vibrato_cents, d.vibrato_cents, 0., 50.);
        self
    }
}

fn read_organ<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<OrganDoc>, D::Error> {
    let value = serde_json::Value::deserialize(d)?;
    Ok(serde_json::from_value::<Option<OrganDoc>>(value)
        .unwrap_or(None)
        .map(OrganDoc::sanitized))
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SynthWaveDoc {
    #[default]
    Sine,
    Saw,
    Square,
    Triangle,
}

/// Real subtractive synthesis settings; native DSP, independent of hosted instruments.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(default)]
pub struct SynthDoc {
    pub wave_a: SynthWaveDoc,
    pub wave_b: SynthWaveDoc,
    pub fm: bool,
    pub fm_index: f32,
    pub level_a: f32,
    pub level_b: f32,
    pub semi_b: f32,
    pub detune_b: f32,
    pub pulse_width: f32,
    pub noise: f32,
    pub attack: f32,
    pub decay: f32,
    pub sustain: f32,
    pub release: f32,
    pub cutoff: f32,
    pub resonance: f32,
    pub filter_env: f32,
    pub highpass: bool,
    pub vibrato_hz: f32,
    pub vibrato_cents: f32,
    pub pitch_drop: f32,
    pub pitch_decay: f32,
    pub gain: f32,
}
impl Default for SynthDoc {
    fn default() -> Self {
        Self {
            wave_a: SynthWaveDoc::Sine,
            wave_b: SynthWaveDoc::Sine,
            fm: false,
            fm_index: 2.,
            level_a: 1.,
            level_b: 0.25,
            semi_b: 12.,
            detune_b: 0.,
            pulse_width: 0.5,
            noise: 0.,
            attack: 0.004,
            decay: 0.,
            sustain: 1.,
            release: 0.09,
            cutoff: 20_000.,
            resonance: 0.,
            filter_env: 0.,
            highpass: false,
            vibrato_hz: 0.,
            vibrato_cents: 0.,
            pitch_drop: 0.,
            pitch_decay: 0.05,
            gain: 1.,
        }
    }
}
impl SynthDoc {
    pub fn sanitized(mut self) -> Self {
        let d = Self::default();
        let finite =
            |v: f32, f: f32, lo: f32, hi: f32| if v.is_finite() { v.clamp(lo, hi) } else { f };
        macro_rules! bound {
            ($field:ident,$lo:expr,$hi:expr) => {
                self.$field = finite(self.$field, d.$field, $lo, $hi);
            };
        }
        bound!(fm_index, 0., 8.);
        bound!(level_a, 0., 4.);
        bound!(level_b, 0., 4.);
        bound!(semi_b, -48., 48.);
        bound!(detune_b, -100., 100.);
        bound!(pulse_width, 0.05, 0.95);
        bound!(noise, 0., 1.);
        bound!(attack, 0.001, 60.);
        bound!(decay, 0., 60.);
        bound!(sustain, 0., 1.);
        bound!(release, 0.002, 60.);
        bound!(cutoff, 20., 20_000.);
        bound!(resonance, 0., 1.);
        bound!(filter_env, 0., 1.5);
        bound!(vibrato_hz, 0., 20.);
        bound!(vibrato_cents, 0., 100.);
        bound!(pitch_drop, -48., 48.);
        bound!(pitch_decay, 0.001, 60.);
        bound!(gain, 0., 4.);
        self
    }
}
fn read_synth<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<SynthDoc>, D::Error> {
    let value = serde_json::Value::deserialize(d)?;
    Ok(serde_json::from_value::<Option<SynthDoc>>(value)
        .unwrap_or(None)
        .map(SynthDoc::sanitized))
}

/// A track's Sampler in a project file: where its sounds come from and its dials.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct SamplerDoc {
    /// `sfz`, `exs` or `audio`.
    pub kind: String,
    /// The instrument or audio file.
    pub path: String,
    /// For `audio`: the key the sample sounds at, and whether it loops.
    pub root_key: u8,
    pub looped: bool,
    /// Non-destructive Quick Sampler trim, in 1/100 percent (missing end = 100%).
    pub trim_start: u16,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trim_end: Option<u16>,
    pub one_shot: bool,
    pub slices: u8,
    /// Slice at detected audio transients rather than at equal intervals.
    pub transient_slices: bool,
    /// Beat-grid slicing based on explicit source tempo (no time stretching).
    pub beat_slices: bool,
    pub beat_bpm_tenths: u16,
    pub beat_division: u8,
    pub beat_tempo_set: Option<bool>,
    /// The dials (Level, Attack, Release).
    pub params: Vec<f32>,
}

/// A track's Deepwater in a project file: the one-shot it plays (empty: the synthesized voice)
/// and its dials in the order of `prowave_engine::deepwater::DEEPWATER_PARAMS`.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct DeepwaterDoc {
    pub sample: String,
    pub params: Vec<f32>,
}

/// A track's Drum Machine in a project file: its sixteen pads.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct DrumsDoc {
    pub pads: Vec<PadDoc>,
}

/// One drum pad in a project file.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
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
}

/// The automation lane of one effect parameter.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct AutoFxDoc {
    pub slot: u8,
    pub param: u8,
    pub points: Vec<[f64; 3]>,
}

/// The automation lane of one send level.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct AutoSendDoc {
    /// The send slot, 0 to `MAX_SENDS - 1`.
    pub slot: u8,
    pub points: Vec<[f64; 3]>,
}

/// A mix group: tracks whose faders, pans, Mute and Solo move together as the flags say.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct AutoInstrumentDoc {
    pub param: u8,
    pub points: Vec<[f64; 3]>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct GroupDoc {
    pub name: String,
    pub volume: bool,
    pub pan: bool,
    pub mute: bool,
    pub solo: bool,
}

impl Default for GroupDoc {
    fn default() -> Self {
        Self {
            name: String::new(),
            volume: true,
            pan: true,
            mute: true,
            solo: true,
        }
    }
}

/// One send of a channel strip.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct SendDoc {
    pub bus: u16,
    pub level: f32,
    pub pre: bool,
}

/// One MIDI FX of a track: its kind ("transposer", "velocity", "scale", "chord", "repeater",
/// "arpeggiator" or "randomizer"), whether it is on and its settings as numbers.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct MidiFxDoc {
    pub kind: String,
    pub on: bool,
    pub settings: Vec<f32>,
    /// The program of a "scripter".
    pub script: String,
}

impl Default for MidiFxDoc {
    fn default() -> Self {
        Self {
            kind: String::new(),
            on: true,
            settings: Vec::new(),
            script: String::new(),
        }
    }
}

impl Default for TrackDoc {
    fn default() -> Self {
        Self {
            name: String::new(),
            kind: TrackKindDoc::Instrument,
            color: [0x4e, 0xb0, 0x4a],
            mute: false,
            solo: false,
            solo_safe: false,
            volume_db: 0.0,
            pan: 0.0,
            inserts: Vec::new(),
            instrument: None,
            vst3_instrument: None,
            category: None,
            transpose: 0,
            velocity: 0,
            key_limit: (0, 127),
            vel_limit: (1, 127),
            send_bus: None,
            send_level: 0.0,
            send_pre: false,
            fx: Vec::new(),
            sends: Vec::new(),
            auto_mode: "Read".into(),
            auto_volume: Vec::new(),
            auto_volume_trim_db: 0.0,
            auto_pan: Vec::new(),
            auto_fx: Vec::new(),
            auto_send: Vec::new(),
            auto_instrument: Vec::new(),
            smart_controls: Vec::new(),
            group: None,
            height: 1.0,
            indent: 0,
            folded: false,
            summing_stack: false,
            vca: None,
            midi_port: None,
            midi_channel: 1,
            midi_program: None,
            midi_bank: None,
            soundfont: None,
            soundfont_bank: 0,
            soundfont_program: 0,
            sampler: None,
            epiano: None,
            organ: None,
            synth: None,
            drums: None,
            deepwater: None,
            icon: None,
            input: 0,
            input_stereo: false,
            output: 0,
            aux_bus: 0,
            midi_fx: Vec::new(),
            groove: false,
            follow_groove: false,
            regions: Vec::new(),
            active_playlist: None,
            playlists: Vec::new(),
        }
    }
}

/// Launch grid for a saved scene cell. Older projects inherit the current scene setting.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum CellLaunchQuantization {
    ClipEnd,
    Beat,
    Bar,
    #[default]
    #[serde(other)]
    Scene,
}
impl CellLaunchQuantization {
    fn inherits(&self) -> bool {
        *self == Self::Scene
    }
}

/// A reusable scene cell references a unique named track and content fingerprint, not a
/// transient arrangement index. Missing/ambiguous references remain inert for recovery.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, Default)]
#[serde(default)]
pub struct ClipCellDoc {
    pub track: String,
    pub kind: String,
    pub slot: u8,
    pub region: String,
    pub fingerprint: String,
    #[serde(default, skip_serializing_if = "CellLaunchQuantization::inherits")]
    pub launch_quantization: CellLaunchQuantization,
}
impl ClipCellDoc {
    pub fn valid(&self) -> bool {
        self.slot < 4
            && !self.track.is_empty()
            && self.track.len() <= 256
            && self.region.len() <= 256
            && matches!(self.kind.as_str(), "Instrument" | "Drummer" | "Audio")
            && self.fingerprint.len() == 64
            && self.fingerprint.bytes().all(|b| b.is_ascii_hexdigit())
    }
}

fn read_clip_bank<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<ClipCellDoc>, D::Error> {
    let value = serde_json::Value::deserialize(d)?;
    Ok(value
        .as_array()
        .map(|xs| {
            xs.iter()
                .take(512)
                .filter_map(|x| serde_json::from_value::<ClipCellDoc>(x.clone()).ok())
                .filter(ClipCellDoc::valid)
                .collect()
        })
        .unwrap_or_default())
}

/// One inactive, flat arrangement inside the same native project archive.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct AlternativeDoc {
    pub name: String,
    pub arrangement: Box<ProjectDoc>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct ProjectDoc {
    pub format_version: u32,
    pub name: String,
    pub tempo: f32,
    pub sig: (u8, u8),
    pub key: String,
    pub position_beats: f64,
    pub cycle: bool,
    pub cycle_start: f64,
    pub cycle_end: f64,
    pub metronome: bool,
    pub count_in: bool,
    /// The Note Pad's text.
    pub notes: String,
    pub master_vol: f32,
    /// The effects on the Stereo Out strip (the master bus), in order.
    pub master_fx: Vec<InsertDoc>,
    pub selected_track: usize,
    pub tracks: Vec<TrackDoc>,
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "read_clip_bank"
    )]
    pub clip_bank: Vec<ClipCellDoc>,
    /// Name of the live arrangement, if alternatives have been created.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub active_alternative: Option<String>,
    /// Other arrangements, sharing the archive media namespace.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub alternatives: Vec<AlternativeDoc>,
    /// Mix groups.
    pub groups: Vec<GroupDoc>,
    /// Tempo changes after the start (Tempo track); `tempo` is the tempo at the start.
    pub tempo_changes: Vec<TempoChangeDoc>,
    /// Whether the start tempo ramps to the first tempo change (a tempo curve).
    pub tempo_ramp: bool,
    /// Marker track.
    pub markers: Vec<MarkerDoc>,
    /// Signature track: time-signature changes after bar 1 (`sig` is the first bar's).
    pub sig_changes: Vec<SigChangeDoc>,
    /// SMPTE frame rate: "24", "25", "29.97" (non-drop), "29.97df" (drop frame) or "30".
    pub smpte_rate: String,
    /// SMPTE time of the project start: hours, minutes, seconds, frames.
    pub smpte_start: [u8; 4],
    /// MIDI output port (by name) that sends MIDI Time Code, if any.
    pub mtc_out: Option<String>,
    /// MIDI input port (by name) that Pro Wave chases MIDI Time Code from, if any.
    pub mtc_in: Option<String>,
    /// Metronome click level in dB (Project Settings > Metronome); `None` keeps the default.
    pub click_volume_db: Option<f32>,
    /// Whether the first beat of a bar has the higher click; `None` keeps the default (yes).
    pub click_accent: Option<bool>,
    /// Bars of count-in before recording, 1 to 4. Files from before this setting have 0: one.
    pub count_in_bars: u8,
    /// Frequency of A4 in Hz (Project Settings > Tuning); `None` is 440.
    pub tuning_hz: Option<f32>,
    /// A Scala scale (`.scl`, the file's text) the synths are tuned to; `None` is equal
    /// temperament.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scale_scl: Option<String>,
    /// A Scala keyboard mapping (`.kbm`, the file's text) that puts the scale on the keys;
    /// `None` runs the scale up from middle C. Not looked at without a scale.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scale_kbm: Option<String>,
    /// MIDI input port (by name) that plays live notes; `None` picks the first keyboard.
    pub midi_in_port: Option<String>,
    /// MIDI output port (by name) that sends MIDI Clock while the song plays, if any.
    pub midi_clock_out: Option<String>,
    /// MIDI input port (by name) whose clock the song follows (start, stop, position, tempo).
    pub midi_clock_in: Option<String>,
    /// Track > Show Master Track: the master strip under the tracks.
    pub show_master_track: bool,
    /// Names of the track-header parts that are hidden (Track > Configure Track Header).
    pub header_hidden: Vec<String>,
}

/// A time-signature change: `num/den` from the start of the 1-based `bar` on.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Default)]
#[serde(default)]
pub struct SigChangeDoc {
    pub bar: u32,
    pub num: u8,
    pub den: u8,
}

/// A marker from `beat` (quarter notes from the start) on.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct MarkerDoc {
    pub beat: f64,
    pub name: String,
    pub color: [u8; 3],
}

/// A tempo change: `bpm` from `beat` (quarter notes from the start) on.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Default)]
#[serde(default)]
pub struct TempoChangeDoc {
    pub beat: f64,
    pub bpm: f32,
    /// Moves in a straight line to the next change's tempo instead of holding (a tempo curve).
    pub ramp: bool,
}

impl Default for ProjectDoc {
    fn default() -> Self {
        Self {
            format_version: BASE_FORMAT_VERSION,
            name: "Untitled".into(),
            tempo: 120.0,
            sig: (4, 4),
            key: "Cmaj".into(),
            position_beats: 0.0,
            cycle: false,
            cycle_start: 0.0,
            cycle_end: 16.0,
            metronome: false,
            count_in: true,
            notes: String::new(),
            master_vol: 0.8,
            master_fx: Vec::new(),
            selected_track: 0,
            tracks: Vec::new(),
            clip_bank: Vec::new(),
            active_alternative: None,
            alternatives: Vec::new(),
            groups: Vec::new(),
            tempo_changes: Vec::new(),
            tempo_ramp: false,
            markers: Vec::new(),
            sig_changes: Vec::new(),
            smpte_rate: "25".into(),
            smpte_start: [1, 0, 0, 0],
            mtc_out: None,
            mtc_in: None,
            click_volume_db: None,
            click_accent: None,
            count_in_bars: 1,
            tuning_hz: None,
            scale_scl: None,
            scale_kbm: None,
            midi_in_port: None,
            midi_clock_out: None,
            midi_clock_in: None,
            show_master_track: false,
            header_hidden: Vec::new(),
        }
    }
}

#[derive(Debug)]
pub enum ProjectError {
    Io(std::io::Error),
    Zip(String),
    Json(String),
    /// The file was written by a newer ProWave.
    NewerVersion(u32),
    /// Not a ProWave project (no `project.json`).
    NotAProject,
    /// The archive unpacks to more than the limit (bytes).
    TooLarge(u64),
}

impl std::fmt::Display for ProjectError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(e) => write!(f, "i/o error: {e}"),
            Self::Zip(e) => write!(f, "invalid project archive: {e}"),
            Self::Json(e) => write!(f, "invalid project.json: {e}"),
            Self::NewerVersion(v) => write!(
                f,
                "project format {v} is newer than this ProWave (supports {FORMAT_VERSION})"
            ),
            Self::NotAProject => write!(f, "not a ProWave project (project.json missing)"),
            Self::TooLarge(limit) => write!(f, "project unpacks to more than {limit} bytes"),
        }
    }
}

impl std::error::Error for ProjectError {}

impl From<std::io::Error> for ProjectError {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e)
    }
}
impl From<zip::result::ZipError> for ProjectError {
    fn from(e: zip::result::ZipError) -> Self {
        Self::Zip(e.to_string())
    }
}

/// An audio file to embed: `source` on disk is stored at `zip_path` (`media/…`) in the archive.
#[derive(Clone, Debug)]
pub struct MediaFile {
    pub zip_path: String,
    pub source: PathBuf,
}

/// True if `p` is a safe archive-relative media path: `media/<name>` with no `..`, root,
/// drive letter or backslash, so `media_dir.join(p)` stays inside `media_dir`. Paths read from
/// `project.json` must pass this before they are opened.
pub fn is_media_path(p: &str) -> bool {
    let Some(rest) = p.strip_prefix(MEDIA_DIR) else {
        return false;
    };
    !rest.is_empty()
        && !p.contains(['\\', ':', '\0'])
        && rest
            .split('/')
            .all(|part| !part.is_empty() && part != "." && part != "..")
}

/// Archive path for the `index`-th media file: `media/<index>_<file name>`, with any character
/// that is not safe in a file name replaced by `_`.
pub fn media_path(index: usize, source: &Path) -> String {
    let name = source
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("audio");
    let clean: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | ' ') {
                c
            } else {
                '_'
            }
        })
        .collect();
    format!("{MEDIA_DIR}{index}_{clean}")
}

/// Writes a private, unique archive beside the destination, flushes it, then atomically
/// replaces the destination. A failed save or two independent app windows cannot share a
/// staging file, overwrite another window's in-progress archive, or follow a stale symlink.
pub fn save(path: &Path, doc: &ProjectDoc, media: &[MediaFile]) -> Result<(), ProjectError> {
    let dir = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let mut tmp = tempfile::Builder::new()
        .prefix(".prowave-save-")
        .tempfile_in(dir)?;
    write_archive(tmp.as_file_mut(), doc, media)?;
    tmp.as_file().sync_all()?;
    publish(tmp, path)?;
    Ok(())
}

/// Moves the finished archive over `path`. Windows refuses that while another save or a virus
/// scanner holds the destination for a moment, so it is tried again for about half a second.
fn publish(mut tmp: tempfile::NamedTempFile, path: &Path) -> std::io::Result<()> {
    let mut tries = 0;
    loop {
        // A failed persist gives the temporary file back; dropping it removes it.
        match tmp.persist(path) {
            Ok(_) => return Ok(()),
            Err(e)
                if cfg!(windows)
                    && tries < 50
                    && e.error.kind() == std::io::ErrorKind::PermissionDenied =>
            {
                tries += 1;
                std::thread::sleep(std::time::Duration::from_millis(10));
                tmp = e.file;
            }
            Err(e) => return Err(e.error),
        }
    }
}

fn write_archive(
    file: &mut File,
    doc: &ProjectDoc,
    media: &[MediaFile],
) -> Result<(), ProjectError> {
    {
        let mut zip = ZipWriter::new(file);
        let deflated = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        // Audio barely compresses: store it as-is (also faster to save and load).
        let stored = SimpleFileOptions::default()
            .compression_method(CompressionMethod::Stored)
            .large_file(true);
        let mut doc = doc.clone();
        // Preserve the v1 envelope for ordinary projects. New arrangement or instrument
        // identities/registrations must be refused by old readers instead of silently lost.
        doc.format_version = if doc.active_alternative.is_some()
            || !doc.alternatives.is_empty()
            || doc
                .clip_bank
                .iter()
                .any(|cell| !cell.launch_quantization.inherits())
            || doc.tracks.iter().any(|t| {
                t.active_playlist.is_some()
                    || !t.playlists.is_empty()
                    || t.organ.is_some()
                    || t.synth.is_some()
                    || t.auto_volume_trim_db != 0.0
                    || t.sampler
                        .as_ref()
                        .is_some_and(|sampler| sampler.beat_slices)
                    || t.vst3_instrument
                        .as_ref()
                        .is_some_and(|instrument| instrument.format == "clap")
            }) {
            FORMAT_VERSION
        } else {
            BASE_FORMAT_VERSION
        };
        let json =
            serde_json::to_vec_pretty(&doc).map_err(|e| ProjectError::Json(e.to_string()))?;
        if json.len() as u64 > MAX_JSON_BYTES {
            return Err(ProjectError::TooLarge(MAX_JSON_BYTES));
        }
        zip.start_file(PROJECT_JSON, deflated)?;
        zip.write_all(&json)?;
        let mut budget = MAX_MEDIA_BYTES;
        for m in media {
            if !is_media_path(&m.zip_path) {
                return Err(ProjectError::Zip(format!("bad media path {}", m.zip_path)));
            }
            zip.start_file(m.zip_path.as_str(), stored)?;
            let f = File::open(&m.source)?;
            if f.metadata()?.len() > budget {
                return Err(ProjectError::TooLarge(MAX_MEDIA_BYTES));
            }
            let copied = std::io::copy(&mut f.take(budget + 1), &mut zip)?;
            if copied > budget {
                return Err(ProjectError::TooLarge(MAX_MEDIA_BYTES));
            }
            budget -= copied;
        }
        zip.finish()?;
    }
    Ok(())
}

/// Reads `path`. Media files are extracted into `media_dir` (keeping their `media/…` names);
/// the returned document's audio paths stay archive-relative, so resolve them with
/// `media_dir.join(path)`. The extraction folder must be fresh when media is present;
/// entries outside `media/`, symlinks and unsafe paths are ignored.
pub fn load(path: &Path, media_dir: &Path) -> Result<ProjectDoc, ProjectError> {
    load_with_limits(path, media_dir, MAX_JSON_BYTES, MAX_MEDIA_BYTES)
}

/// Reads only the arrangement, without extracting audio files.
pub fn read_document(path: &Path) -> Result<ProjectDoc, ProjectError> {
    let mut zip = ZipArchive::new(File::open(path)?)?;
    read_doc(&mut zip, MAX_JSON_BYTES)
}

fn read_doc<R: Read + std::io::Seek>(
    zip: &mut ZipArchive<R>,
    max_json: u64,
) -> Result<ProjectDoc, ProjectError> {
    let doc: ProjectDoc = {
        let mut entry = zip
            .by_name(PROJECT_JSON)
            .map_err(|_| ProjectError::NotAProject)?;
        let mut json = String::new();
        // Read at most one byte past the limit, so a bomb is detected without unpacking it.
        (&mut entry).take(max_json + 1).read_to_string(&mut json)?;
        if json.len() as u64 > max_json {
            return Err(ProjectError::TooLarge(max_json));
        }
        serde_json::from_str(&json).map_err(|e| ProjectError::Json(e.to_string()))?
    };
    if doc.format_version > FORMAT_VERSION {
        return Err(ProjectError::NewerVersion(doc.format_version));
    }
    for alternative in &doc.alternatives {
        if alternative.arrangement.format_version > FORMAT_VERSION {
            return Err(ProjectError::NewerVersion(
                alternative.arrangement.format_version,
            ));
        }
    }
    Ok(doc)
}

fn load_with_limits(
    path: &Path,
    media_dir: &Path,
    max_json: u64,
    max_media: u64,
) -> Result<ProjectDoc, ProjectError> {
    let mut zip = ZipArchive::new(File::open(path)?)?;
    let doc = read_doc(&mut zip, max_json)?;
    let mut budget = max_media;
    let mut owns_output = false;
    let extracted = (|| -> Result<(), ProjectError> {
        for i in 0..zip.len() {
            let mut entry = zip.by_index(i)?;
            // Only archive-relative ordinary media files; ignore traversal, symlinks,
            // foreign entries and invalid media names without creating anything outside.
            if entry.is_dir()
                || entry.is_symlink()
                || !entry.name().is_ok_and(|name| is_media_path(name.as_ref()))
            {
                continue;
            }
            let Some(rel) = entry.enclosed_name() else {
                continue;
            };
            if entry.size() > budget {
                return Err(ProjectError::TooLarge(max_media));
            }
            if !owns_output {
                // App opens use their own fresh extraction folder. Never overwrite or
                // clean up a caller's existing folder, even if a stale cache exists.
                if let Some(parent) = media_dir.parent().filter(|p| !p.as_os_str().is_empty()) {
                    std::fs::create_dir_all(parent)?;
                }
                std::fs::create_dir(media_dir)?;
                owns_output = true;
            }
            let out = media_dir.join(&rel);
            if let Some(parent) = out.parent() {
                std::fs::create_dir_all(parent)?;
            }
            // No duplicate entries, case-collisions on case-insensitive filesystems, or
            // pre-existing destinations may overwrite an already-extracted audio file.
            let mut f = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&out)?;
            let copied = std::io::copy(&mut (&mut entry).take(budget + 1), &mut f)?;
            if copied > budget {
                return Err(ProjectError::TooLarge(max_media));
            }
            budget -= copied;
        }
        Ok(())
    })();
    if extracted.is_err() && owns_output {
        let _ = std::fs::remove_dir_all(media_dir);
    }
    extracted?;
    Ok(doc)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn sample_doc() -> ProjectDoc {
        ProjectDoc {
            name: "Song".into(),
            tempo: 98.5,
            cycle: true,
            tracks: vec![
                TrackDoc {
                    name: "Keys".into(),
                    inserts: vec!["Channel EQ".into()],
                    instrument: Some("E-Piano".into()),
                    category: Some("Keyboards".into()),
                    key_limit: (36, 96),
                    send_bus: Some(3),
                    regions: vec![RegionDoc {
                        name: "Keys".into(),
                        start_bar: 1.0,
                        len_bars: 4.0,
                        notes: vec![NoteDoc {
                            start: 0.5,
                            len: 1.0,
                            pitch: 60,
                            vel: 90,
                        }],
                        quantize: Some(0.25),
                        ..RegionDoc::default()
                    }],
                    ..TrackDoc::default()
                },
                TrackDoc {
                    name: "Vox".into(),
                    kind: TrackKindDoc::Audio,
                    regions: vec![RegionDoc {
                        name: "take".into(),
                        audio: Some("media/0_take 1.wav".into()),
                        ..RegionDoc::default()
                    }],
                    ..TrackDoc::default()
                },
            ],
            ..ProjectDoc::default()
        }
    }

    #[test]
    fn vst3_state_is_bounded_even_hex_without_inspecting_executables() {
        assert!(Vst3InstrumentDoc::valid_state_hex(""));
        assert!(Vst3InstrumentDoc::valid_state_hex("040000000000003f"));
        assert!(!Vst3InstrumentDoc::valid_state_hex("abc"));
        assert!(!Vst3InstrumentDoc::valid_state_hex("00é0"));
        assert!(!Vst3InstrumentDoc::valid_state_hex(
            &"00".repeat(Vst3InstrumentDoc::MAX_STATE_BYTES + 1)
        ));
    }

    #[test]
    fn optional_vst3_instrument_document_is_backward_compatible_and_data_only() {
        let old: TrackDoc = serde_json::from_str(r#"{"name":"old"}"#).unwrap();
        assert_eq!(old.name, "old");
        assert!(old.vst3_instrument.is_none());
        assert!(serde_json::to_value(&old)
            .unwrap()
            .get("vst3_instrument")
            .is_none());
        let malformed: TrackDoc =
            serde_json::from_str(r#"{"name":"keep","vst3_instrument":{"path":123}}"#).unwrap();
        assert_eq!(malformed.name, "keep");
        assert!(malformed.vst3_instrument.is_none());
        let dir = tempfile::tempdir().unwrap();
        let missing = dir.path().join("not-installed.vst3");
        let v = Vst3InstrumentDoc {
            format: "vst3".into(),
            path: missing.to_string_lossy().into_owned(),
            class_id: "0123456789abcdef0123456789abcdef".into(),
            name: "Unavailable Test Synth".into(),
            state_hex: String::new(),
            parameters: Vec::new(),
            parameter_info: Vec::new(),
        };
        assert!(v.valid_identity());
        assert!(!missing.exists());
        let doc = ProjectDoc {
            tracks: vec![TrackDoc {
                vst3_instrument: Some(v.clone()),
                ..TrackDoc::default()
            }],
            ..ProjectDoc::default()
        };
        let path = dir.path().join("reference.prowave");
        save(&path, &doc, &[]).unwrap();
        let loaded = load(&path, &dir.path().join("media")).unwrap();
        assert_eq!(loaded.tracks[0].vst3_instrument, Some(v));
        assert_eq!(loaded, doc);
        assert!(!missing.exists());
    }

    #[test]
    fn instrument_format_defaults_to_vst3_and_clap_ids_are_not_hex_or_casefolded() {
        let v: Vst3InstrumentDoc=serde_json::from_str(r#"{"path":"/tmp/old.vst3","class_id":"abcdef0123456789abcdef0123456789","name":"Old"}"#).unwrap();
        assert_eq!(v.format, "vst3");
        assert!(v.valid_identity());
        assert!(serde_json::to_value(&v).unwrap().get("format").is_none());
        let mut c = Vst3InstrumentDoc {
            format: "clap".into(),
            path: "/tmp/Instrument.clap".into(),
            class_id: "org.example.Synth".into(),
            name: "CLAP".into(),
            ..Default::default()
        };
        assert!(c.valid_identity());
        let loaded: Vst3InstrumentDoc =
            serde_json::from_value(serde_json::to_value(&c).unwrap()).unwrap();
        assert_eq!(loaded, c);
        assert_eq!(loaded.class_id, "org.example.Synth");
        c.class_id = "invalid\nID".into();
        assert!(!c.valid_identity());
        c.class_id = "org.example.Synth".into();
        c.format = "unknown".into();
        assert!(!c.valid_identity());
        c.format = "clap".into();
        c.path = "/tmp/Instrument.vst3".into();
        assert!(!c.valid_identity());
    }

    #[test]
    fn vst3_identity_validation_preserves_portable_reference_paths_without_resolving() {
        let mut v = Vst3InstrumentDoc {
            format: "vst3".into(),
            path: "/example/不存在.vst3".into(),
            class_id: "ABCDEF0123456789ABCDEF0123456789".into(),
            name: "Synth".into(),
            state_hex: String::new(),
            parameters: Vec::new(),
            parameter_info: Vec::new(),
        };
        assert!(v.valid_identity());
        for path in [
            r"C:\Program Files\Common Files\VST3\Synth.vst3",
            r"\\server\share\Synth.vst3",
            r"\\?\C:\VST3\Synth.vst3",
        ] {
            v.path = path.into();
            assert!(v.valid_identity(), "{path}");
        }
        for path in [
            "",
            "relative.vst3",
            "../bad.vst3",
            "/tmp/../bad.vst3",
            "C:relative.vst3",
            "/tmp/bad\0.vst3",
            "https://example.com/bad.vst3",
        ] {
            v.path = path.into();
            assert!(!v.valid_identity(), "{path:?}");
        }
        v.path = "/tmp/synth.vst3".into();
        v.class_id = "invalid".into();
        assert!(!v.valid_identity());
        v.name = "\n".into();
        assert_eq!(v.display_name(), "synth.vst3");
    }

    #[test]
    fn round_trip_keeps_document_and_media() {
        let dir = tempfile::tempdir().unwrap();
        let audio = dir.path().join("take 1.wav");
        std::fs::write(&audio, b"RIFF fake audio bytes").unwrap();
        let file = dir.path().join("song.prowave");
        let media = vec![MediaFile {
            zip_path: media_path(0, &audio),
            source: audio.clone(),
        }];
        assert_eq!(media[0].zip_path, "media/0_take 1.wav");
        save(&file, &sample_doc(), &media).unwrap();

        let out = dir.path().join("extracted");
        let doc = load(&file, &out).unwrap();
        assert_eq!(doc, sample_doc());
        let bytes = std::fs::read(out.join("media/0_take 1.wav")).unwrap();
        assert_eq!(bytes, b"RIFF fake audio bytes");
        assert!(!file.with_extension("prowave.tmp").exists());
    }

    #[test]
    fn aux_and_folder_tracks_round_trip_with_their_nesting() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("stack.prowave");
        let track = |name: &str, kind, indent, folded| TrackDoc {
            name: name.into(),
            kind,
            indent,
            folded,
            ..TrackDoc::default()
        };
        let doc = ProjectDoc {
            tracks: vec![
                track("Drums", TrackKindDoc::Folder, 0, true),
                track("Kick", TrackKindDoc::Instrument, 1, false),
                track("Sub", TrackKindDoc::Folder, 1, false),
                track("Rev", TrackKindDoc::Aux, 0, false),
            ],
            ..ProjectDoc::default()
        };
        save(&file, &doc, &[]).unwrap();
        let back = load(&file, &dir.path().join("m")).unwrap();
        assert_eq!(back, doc);
        assert_eq!(back.tracks[0].kind, TrackKindDoc::Folder);
        assert!(back.tracks[0].folded && back.tracks[2].indent == 1);
        assert_eq!(back.tracks[3].kind, TrackKindDoc::Aux);
    }

    #[test]
    fn missing_fields_take_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("old.prowave");
        let mut zip = ZipWriter::new(File::create(&file).unwrap());
        zip.start_file(PROJECT_JSON, SimpleFileOptions::default())
            .unwrap();
        zip.write_all(br#"{"format_version":1,"name":"Old","tracks":[{"name":"A"}]}"#)
            .unwrap();
        zip.finish().unwrap();
        let doc = load(&file, &dir.path().join("m")).unwrap();
        assert_eq!(doc.name, "Old");
        assert_eq!(doc.tempo, 120.0);
        assert_eq!(doc.tracks[0].vel_limit, (1, 127));
        assert_eq!((doc.tracks[0].indent, doc.tracks[0].folded), (0, false));
    }

    #[test]
    fn alternatives_and_clap_archives_protect_data_from_older_version_1_readers() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("version.prowave");
        let mut doc = ProjectDoc::default();
        save(&file, &doc, &[]).unwrap();
        assert_eq!(read_document(&file).unwrap().format_version, 1);

        doc.active_alternative = Some("Main".into());
        doc.alternatives.push(AlternativeDoc {
            name: "Mix".into(),
            arrangement: Box::default(),
        });
        save(&file, &doc, &[]).unwrap();
        let back = read_document(&file).unwrap();
        // Historical ProWave readers reject formats higher than 1; they must not save away
        // the inactive arrangement data. The current reader retains it.
        assert_eq!(back.format_version, 2);
        assert!(back.format_version > 1);
        assert_eq!(back.alternatives, doc.alternatives);

        doc.active_alternative = None;
        doc.alternatives.clear();
        doc.tracks.push(TrackDoc {
            vst3_instrument: Some(Vst3InstrumentDoc {
                format: "clap".into(),
                path: "/test/instrument.clap".into(),
                class_id: "org.test.instrument".into(),
                ..Default::default()
            }),
            ..Default::default()
        });
        save(&file, &doc, &[]).unwrap();
        let back = read_document(&file).unwrap();
        assert_eq!(back.format_version, 2);
        assert_eq!(back.tracks, doc.tracks);
        // Existing VST3-only projects remain readable by version-1 readers.
        doc.tracks[0].vst3_instrument.as_mut().unwrap().format = "vst3".into();
        save(&file, &doc, &[]).unwrap();
        assert_eq!(read_document(&file).unwrap().format_version, 1);
    }

    #[test]
    fn custom_instrument_registrations_are_protected_from_old_readers() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("custom-registration.prowave");
        let mut doc = ProjectDoc {
            tracks: vec![TrackDoc {
                organ: Some(OrganDoc::default()),
                ..TrackDoc::default()
            }],
            ..ProjectDoc::default()
        };
        save(&file, &doc, &[]).unwrap();
        let loaded = read_document(&file).unwrap();
        assert_eq!(loaded.format_version, 2);
        assert!(loaded.tracks[0].organ.is_some());
        doc.tracks[0].organ = None;
        doc.tracks[0].synth = Some(SynthDoc::default());
        save(&file, &doc, &[]).unwrap();
        let loaded = read_document(&file).unwrap();
        assert_eq!(loaded.format_version, 2);
        assert!(loaded.tracks[0].synth.is_some());
    }

    #[test]
    fn new_performance_and_automation_settings_use_v2_only_when_needed() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("new-editing.prowave");
        let mut doc = ProjectDoc {
            tracks: vec![TrackDoc::default()],
            ..ProjectDoc::default()
        };
        save(&file, &doc, &[]).unwrap();
        assert_eq!(read_document(&file).unwrap().format_version, 1);
        doc.tracks[0].auto_volume_trim_db = -6.0;
        save(&file, &doc, &[]).unwrap();
        let loaded = read_document(&file).unwrap();
        assert_eq!(loaded.format_version, 2);
        assert_eq!(loaded.tracks[0].auto_volume_trim_db, -6.0);
        doc.tracks[0].auto_volume_trim_db = 0.0;
        doc.tracks[0].sampler = Some(SamplerDoc {
            beat_slices: true,
            beat_bpm_tenths: 1220,
            beat_division: 8,
            ..Default::default()
        });
        save(&file, &doc, &[]).unwrap();
        let loaded = read_document(&file).unwrap();
        assert_eq!(loaded.format_version, 2);
        assert!(loaded.tracks[0].sampler.as_ref().unwrap().beat_slices);
        doc.tracks[0].sampler = None;
        doc.clip_bank.push(ClipCellDoc {
            track: "Track".into(),
            region: "Region".into(),
            kind: "Instrument".into(),
            fingerprint: "a".repeat(64),
            slot: 0,
            launch_quantization: CellLaunchQuantization::Beat,
        });
        save(&file, &doc, &[]).unwrap();
        let loaded = read_document(&file).unwrap();
        assert_eq!(loaded.format_version, 2);
        assert_eq!(loaded.clip_bank, doc.clip_bank);
    }

    #[test]
    fn rejects_newer_versions_and_non_projects() {
        let dir = tempfile::tempdir().unwrap();
        let newer = dir.path().join("new.prowave");
        let mut zip = ZipWriter::new(File::create(&newer).unwrap());
        zip.start_file(PROJECT_JSON, SimpleFileOptions::default())
            .unwrap();
        zip.write_all(br#"{"format_version":99}"#).unwrap();
        zip.finish().unwrap();
        assert!(matches!(
            load(&newer, dir.path()),
            Err(ProjectError::NewerVersion(99))
        ));

        let other = dir.path().join("other.zip");
        let mut zip = ZipWriter::new(File::create(&other).unwrap());
        zip.start_file("readme.txt", SimpleFileOptions::default())
            .unwrap();
        zip.finish().unwrap();
        assert!(matches!(
            load(&other, dir.path()),
            Err(ProjectError::NotAProject)
        ));

        let junk = dir.path().join("junk.prowave");
        std::fs::write(&junk, b"not a zip").unwrap();
        assert!(matches!(load(&junk, dir.path()), Err(ProjectError::Zip(_))));
    }

    #[test]
    fn entries_outside_media_or_escaping_are_not_extracted() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("evil.prowave");
        let mut zip = ZipWriter::new(File::create(&file).unwrap());
        zip.start_file(PROJECT_JSON, SimpleFileOptions::default())
            .unwrap();
        zip.write_all(b"{}").unwrap();
        zip.start_file("../escape.txt", SimpleFileOptions::default())
            .unwrap();
        zip.write_all(b"x").unwrap();
        zip.start_file("other/file.txt", SimpleFileOptions::default())
            .unwrap();
        zip.write_all(b"x").unwrap();
        zip.finish().unwrap();
        let out = dir.path().join("out");
        load(&file, &out).unwrap();
        assert!(!dir.path().join("escape.txt").exists());
        assert!(!out.join("other").exists());
    }

    #[test]
    fn a_region_saved_before_the_part_fields_plays_its_whole_file() {
        // Files from before the split work have neither field: the defaults are the whole file.
        let old: RegionDoc =
            serde_json::from_str(r#"{"name":"Take","audio":"media/0_take.wav","len_bars":4.0}"#)
                .unwrap();
        assert_eq!((old.audio_start, old.audio_frames), (0, None));
        let saved = RegionDoc {
            audio_start: 5,
            audio_frames: Some(9),
            ..RegionDoc::default()
        };
        let back: RegionDoc =
            serde_json::from_str(&serde_json::to_string(&saved).unwrap()).unwrap();
        assert_eq!((back.audio_start, back.audio_frames), (5, Some(9)));
    }

    #[test]
    fn failed_save_preserves_previous_project_and_ignores_stale_staging_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("song.prowave");
        let stale = path.with_extension("prowave.tmp");
        std::fs::write(&stale, b"other process staging data").unwrap();
        let original = ProjectDoc {
            tempo: 91.0,
            ..Default::default()
        };
        save(&path, &original, &[]).unwrap();
        let before = std::fs::read(&path).unwrap();
        let changed = ProjectDoc {
            tempo: 130.0,
            ..Default::default()
        };
        let missing = [MediaFile {
            source: dir.path().join("missing.wav"),
            zip_path: "media/0_missing.wav".into(),
        }];
        assert!(save(&path, &changed, &missing).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), before);
        assert_eq!(
            std::fs::read(&stale).unwrap(),
            b"other process staging data"
        );
        assert_eq!(read_document(&path).unwrap().tempo, 91.0);
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 2);
    }

    #[test]
    fn concurrent_saves_publish_only_complete_independent_archives() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("song.prowave");
        let a = ProjectDoc {
            tempo: 90.0,
            name: "First".into(),
            ..Default::default()
        };
        let b = ProjectDoc {
            tempo: 140.0,
            name: "Second".into(),
            ..Default::default()
        };
        let barrier = std::sync::Barrier::new(2);
        // Both saves may finish in either order; every visible destination must be one
        // complete archive, not interleaved writes to a shared temporary file.
        std::thread::scope(|scope| {
            let one = scope.spawn(|| {
                barrier.wait();
                save(&path, &a, &[])
            });
            let two = scope.spawn(|| {
                barrier.wait();
                save(&path, &b, &[])
            });
            one.join().unwrap().unwrap();
            two.join().unwrap().unwrap();
        });
        let result = read_document(&path).unwrap();
        assert!(
            (result.name == "First" && result.tempo == 90.0)
                || (result.name == "Second" && result.tempo == 140.0)
        );
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn save_refuses_media_paths_outside_media() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("a.wav");
        std::fs::write(&src, b"x").unwrap();
        let bad = [MediaFile {
            zip_path: "../a.wav".into(),
            source: src,
        }];
        assert!(save(&dir.path().join("p.prowave"), &ProjectDoc::default(), &bad).is_err());
        assert!(
            !dir.path().join("p.prowave.tmp").exists(),
            "temp file cleaned up"
        );
    }

    #[test]
    fn only_plain_media_paths_are_accepted() {
        assert!(is_media_path("media/0_kick.wav"));
        assert!(is_media_path("media/sub/1_vox.aif"));
        for bad in [
            "media/",
            "media/../secret.wav",
            "media/a/../../x.wav",
            "media//x.wav",
            "media/./x.wav",
            "media\\..\\x.wav",
            "media/C:/Windows/x.wav",
            "/etc/passwd",
            "C:\\Users\\me\\private.wav",
            "other/x.wav",
        ] {
            assert!(!is_media_path(bad), "{bad}");
        }
    }

    fn archive_with(dir: &Path, entries: &[(&str, &[u8])]) -> PathBuf {
        let file = dir.join("bomb.prowave");
        let mut zip = ZipWriter::new(File::create(&file).unwrap());
        for (name, data) in entries {
            zip.start_file(*name, SimpleFileOptions::default()).unwrap();
            zip.write_all(data).unwrap();
        }
        zip.finish().unwrap();
        file
    }

    #[test]
    fn oversized_project_json_is_rejected() {
        let dir = tempfile::tempdir().unwrap();
        let json = format!("{{\"name\": \"{}\"}}", "x".repeat(200));
        let file = archive_with(dir.path(), &[(PROJECT_JSON, json.as_bytes())]);
        let out = dir.path().join("out");
        assert!(matches!(
            load_with_limits(&file, &out, 100, 1000),
            Err(ProjectError::TooLarge(100))
        ));
        assert!(load_with_limits(&file, &out, 1000, 1000).is_ok());
    }

    #[test]
    fn opening_media_never_overwrites_or_deletes_existing_extraction_folder() {
        let dir = tempfile::tempdir().unwrap();
        let file = archive_with(
            dir.path(),
            &[
                (PROJECT_JSON, b"{}"),
                ("media/take.wav", b"new"),
                ("media/../escape.wav", b"bad"),
            ],
        );
        let out = dir.path().join("existing");
        std::fs::create_dir_all(out.join("media")).unwrap();
        std::fs::write(out.join("media/take.wav"), b"keep").unwrap();
        assert!(load(&file, &out).is_err());
        assert_eq!(std::fs::read(out.join("media/take.wav")).unwrap(), b"keep");
        let fresh = dir.path().join("new-media");
        load(&file, &fresh).unwrap();
        assert_eq!(std::fs::read(fresh.join("media/take.wav")).unwrap(), b"new");
        assert!(!fresh.join("escape.wav").exists());
    }

    #[test]
    fn media_beyond_the_budget_is_rejected_and_removed() {
        let dir = tempfile::tempdir().unwrap();
        let big = vec![0u8; 600];
        let file = archive_with(
            dir.path(),
            &[
                (PROJECT_JSON, b"{}"),
                ("media/0_a.wav", &big),
                ("media/1_b.wav", &big),
            ],
        );
        let out = dir.path().join("out");
        assert!(matches!(
            load_with_limits(&file, &out, 1000, 1000),
            Err(ProjectError::TooLarge(1000))
        ));
        assert!(!out.exists(), "partial extraction removed");
        assert!(load_with_limits(&file, &out, 1000, 1200).is_ok());
    }
}
