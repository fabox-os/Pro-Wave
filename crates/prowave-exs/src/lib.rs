//! EXS24 instrument reading: the Logic-format half of the Sampler's import (Logic Pro's
//! Sampler, the EXS24 successor, opens `.exs` instruments).
//!
//! An `.exs` file is a sequence of blocks with an 84-byte header: the instrument header, zones,
//! groups, sample references, a parameters block (the instrument's filter, envelopes, LFOs and
//! modulation matrix) and a few blocks only Logic itself needs, which are skipped. The layout
//! follows the reverse-engineered EXS24 descriptions of
//! <https://github.com/asatamax/tonverk-elmulti-converter/blob/main/docs/EXS24_FORMAT_SPEC.md>
//! and of the ConvertWithMoss project (<https://github.com/git-moss/ConvertWithMoss>), and was
//! checked against one instrument saved by Logic Pro X 10.6. No code of either is used.
//!
//! Instruments are untrusted input, so the reader caps the file, block, zone, group, sample and
//! parameter counts and refuses blocks whose declared size runs past the end of the file. A
//! sample reference in EXS is normally an absolute path; the reader never opens it, returns it
//! as written, and exposes [`Sample::file_name_is_safe`] so an importer can resolve the bare
//! file name inside the instrument's own directory instead.
#![deny(clippy::unwrap_used, clippy::expect_used)]

use std::fmt;
use std::path::Path;

mod blocks;
pub mod params;
mod records;
pub mod units;

pub use params::{Modulator, Parameters};

/// The largest `.exs` file the reader accepts (16 MiB). Real instruments are far smaller.
pub const MAX_FILE_BYTES: usize = 16 * 1024 * 1024;

/// The most blocks one instrument may contain.
pub const MAX_BLOCKS: usize = 131_072;

/// The most zones one instrument may define.
pub const MAX_ZONES: usize = 65_536;

/// The most groups one instrument may define.
pub const MAX_GROUPS: usize = 16_384;

/// The most sample references one instrument may define.
pub const MAX_SAMPLES: usize = 65_536;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ByteOrder {
    Little,
    Big,
}

/// How a zone's loop plays (EXS's `loopDirection`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LoopDirection {
    #[default]
    Forward,
    Backward,
    PingPong,
}

/// One zone: a sample and the keys, velocities and playback settings that select it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Zone {
    /// The lowest and highest MIDI key the zone answers to (inclusive).
    pub key_low: u8,
    pub key_high: u8,
    /// The lowest and highest MIDI velocity the zone answers to (inclusive): every velocity
    /// when the zone's velocity range is switched off.
    pub vel_low: u8,
    pub vel_high: u8,
    /// The MIDI key whose pitch the sample was recorded at.
    pub root_key: u8,
    /// Fine tuning in cents, and coarse tuning in semitones.
    pub fine_tuning: i8,
    pub coarse_tuning: i8,
    /// Stereo position (-50 left to 50 right) and volume adjust in dB, as EXS stores them.
    pub pan: i8,
    pub volume_adjust: i8,
    /// Play the sample once, ignoring note-off (`oneshot`).
    pub one_shot: bool,
    /// Whether the note's pitch shifts the sample (`!pitch` clear).
    pub pitch_tracking: bool,
    pub reverse: bool,
    /// Sample bounds in frames.
    pub sample_start: u32,
    pub sample_end: u32,
    pub loop_start: u32,
    pub loop_end: u32,
    pub loop_enabled: bool,
    pub loop_equal_power: bool,
    /// Play past the loop when the key is released, instead of continuing to loop.
    pub loop_play_to_end_on_release: bool,
    pub loop_direction: LoopDirection,
    /// The group this zone belongs to, when the index resolves.
    pub group: Option<usize>,
    /// The sample this zone plays, when the index resolves.
    pub sample: Option<usize>,
}

/// What must be true for a group to sound (the group's "Enable by" setting).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Enable {
    #[default]
    Always,
    /// A key switch: the group sounds after this key was pressed.
    Note(u8),
    RoundRobin,
    /// A controller's value within `low..=high` (64 is the sustain pedal).
    Control {
        number: u8,
        low: u8,
        high: u8,
    },
    Bend,
    /// Notes of this MIDI channel only.
    Channel(u8),
    /// Notes with this articulation ID only.
    Articulation(u8),
    Tempo,
}

/// A group: settings shared by zones.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Group {
    pub name: String,
    /// Volume in dB and pan (-50 to 50), added to each zone's.
    pub volume: i8,
    pub pan: i8,
    /// Voices the group may play; 0 means unlimited.
    pub polyphony: u8,
    pub muted: bool,
    /// The exclusive (choke) group number, 0 for none.
    pub exclusive: u8,
    pub vel_low: u8,
    pub vel_high: u8,
    /// Release-trigger time in milliseconds.
    pub release_trigger_time: u16,
    /// The group plays when a key is let go, not when it is pressed.
    pub release_trigger: bool,
    /// The group this one follows in a round robin; `None` for the first.
    pub round_robin_position: Option<u32>,
    pub enable: Enable,
    pub start_note: u8,
    pub end_note: u8,
}

/// A sample reference (EXS stores the path, not the audio).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sample {
    /// The block's object name.
    pub name: String,
    /// Length in frames, sample rate in Hz, bit depth and channel count.
    pub length: u32,
    pub sample_rate: u32,
    pub bit_depth: u32,
    pub channels: u32,
    /// The file type recorded in the instrument (`WAVE`, `AIFF`, ...).
    pub file_type: String,
    /// The path exactly as the instrument stores it. EXS normally writes an absolute path.
    pub file_path: String,
    /// The bare file name, which an importer can resolve inside the instrument's directory.
    pub file_name: String,
}

impl Sample {
    /// Whether [`file_name`](Self::file_name) is a single name that cannot leave the directory
    /// it is resolved in: not empty, not `.` or `..`, and with no path separator.
    pub fn file_name_is_safe(&self) -> bool {
        !self.file_name.is_empty()
            && self.file_name != "."
            && self.file_name != ".."
            && !self
                .file_name
                .chars()
                .any(|c| matches!(c, '/' | '\\' | '\0'))
    }
}

/// An instrument read from EXS.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Instrument {
    pub name: String,
    pub byte_order: ByteOrder,
    pub zones: Vec<Zone>,
    pub groups: Vec<Group>,
    pub samples: Vec<Sample>,
    /// The instrument's settings; empty when the file has no parameters block.
    pub parameters: Parameters,
}

/// Why an instrument could not be read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    /// The file is larger than [`MAX_FILE_BYTES`].
    TooLarge { limit: usize },
    /// The file does not begin with an EXS header block.
    NotExs,
    /// A block's declared data runs past the end of the file, or a block is shorter than its
    /// documented fields.
    Truncated,
    /// A block header is not an EXS block header.
    BadSignature { signature: u32 },
    /// The instrument contains more than [`MAX_BLOCKS`] blocks.
    TooManyBlocks { limit: usize },
    /// The instrument defines more than [`MAX_ZONES`] zones.
    TooManyZones { limit: usize },
    /// The instrument defines more than [`MAX_GROUPS`] groups.
    TooManyGroups { limit: usize },
    /// The instrument defines more than [`MAX_SAMPLES`] sample references.
    TooManySamples { limit: usize },
    /// The file could not be read.
    Io(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooLarge { limit } => write!(f, "the instrument is larger than {limit} bytes"),
            Self::NotExs => f.write_str("the file is not an EXS instrument"),
            Self::Truncated => f.write_str("a block runs past the end of the file"),
            Self::BadSignature { signature } => {
                write!(f, "unknown block signature {signature:#010x}")
            }
            Self::TooManyBlocks { limit } => {
                write!(f, "the instrument has more than {limit} blocks")
            }
            Self::TooManyZones { limit } => write!(f, "the instrument has more than {limit} zones"),
            Self::TooManyGroups { limit } => {
                write!(f, "the instrument has more than {limit} groups")
            }
            Self::TooManySamples { limit } => {
                write!(f, "the instrument has more than {limit} samples")
            }
            Self::Io(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for Error {}

/// Reads an EXS instrument from a file, refusing one larger than [`MAX_FILE_BYTES`] before it
/// is read.
pub fn load(path: &Path) -> Result<Instrument, Error> {
    let metadata =
        std::fs::metadata(path).map_err(|e| Error::Io(format!("{}: {e}", path.display())))?;
    if metadata.len() > MAX_FILE_BYTES as u64 {
        return Err(Error::TooLarge {
            limit: MAX_FILE_BYTES,
        });
    }
    let bytes = std::fs::read(path).map_err(|e| Error::Io(format!("{}: {e}", path.display())))?;
    parse(&bytes)
}

/// Reads an EXS instrument from bytes already in memory.
pub fn parse(bytes: &[u8]) -> Result<Instrument, Error> {
    records::parse(bytes)
}
