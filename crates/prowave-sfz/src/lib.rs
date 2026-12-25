//! SFZ sampler instrument reading: the import half of the Sampler (Logic Pro's Sampler, the
//! EXS24 successor, imports SFZ as well as EXS).
//!
//! The reader turns an SFZ text instrument into [regions](Region): the sample each region
//! plays, its key and velocity range, its root key, tuning, gain, pan, loop and amplitude
//! envelope, the pitch and filter envelopes and LFOs, with `<global>`, `<master>` and `<group>` settings inherited as the format
//! specifies. Values are clamped to the ranges a sampler voice can use, so a malformed
//! instrument cannot push a parameter outside the engine's envelope.
//!
//! SFZ files are untrusted input (they arrive with downloaded instruments and in project
//! archives): the reader caps the file size, the region and opcode counts and the sample path
//! length, and it refuses any sample reference that is absolute or walks out of the instrument
//! directory (`..`, a Windows drive or a UNC path). `#include` is deliberately not followed,
//! for the same reason: an instrument must not be able to name another file to read.
//!
//! ```
//! use prowave_sfz::{parse, LoopMode};
//!
//! let instrument = parse("<region> sample=kick.wav key=36 loop_mode=one_shot").unwrap();
//! assert_eq!(instrument.regions[0].sample, "kick.wav");
//! assert_eq!(instrument.regions[0].loop_mode, LoopMode::OneShot);
//! ```
#![deny(clippy::unwrap_used, clippy::expect_used)]

use std::fmt;
use std::io::Read;
use std::path::Path;

mod modulation;
mod parser;
mod values;

pub use modulation::{Lfo, ModEnvelope};

use parser::Parser;
use values::{strip_comment, tokenize};

/// The largest SFZ file the reader accepts (16 MiB). Real instruments are far smaller; the cap
/// keeps a hostile file from forcing a large allocation before it is rejected.
pub const MAX_FILE_BYTES: usize = 16 * 1024 * 1024;

/// The most regions one instrument may define.
pub const MAX_REGIONS: usize = 65_536;

/// The most opcodes one instrument may contain, across every section.
pub const MAX_OPCODES: usize = 1_000_000;

/// The longest sample path (relative to the instrument) a region may name.
pub const MAX_SAMPLE_PATH: usize = 1024;

/// The most characters kept of a `group_label`.
const MAX_LABEL: usize = 64;

/// How a region's sample loops, from SFZ's `loop_mode`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LoopMode {
    /// Play once and stop at the end of the sample (`no_loop`, the default).
    #[default]
    NoLoop,
    /// Ignore loop points and play to the end (`one_shot`, for drum hits).
    OneShot,
    /// Loop for as long as the key is held and through its release (`loop_continuous`).
    Continuous,
    /// Loop while the key is held; the release plays the tail after the loop
    /// (`loop_sustain`).
    Sustain,
}

/// A region's amplitude envelope, in seconds and a 0..=1 sustain level
/// (SFZ `ampeg_attack`/`ampeg_hold`/`ampeg_decay`/`ampeg_sustain`/`ampeg_release`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AmpEnvelope {
    pub attack: f32,
    pub hold: f32,
    pub decay: f32,
    /// Sustain level as a fraction: SFZ's percentage divided by 100.
    pub sustain: f32,
    pub release: f32,
}

impl Default for AmpEnvelope {
    /// SFZ's defaults: no attack, hold or decay, full sustain, and an instant release.
    fn default() -> Self {
        Self {
            attack: 0.0,
            hold: 0.0,
            decay: 0.0,
            sustain: 1.0,
            release: 0.0,
        }
    }
}

/// What a region's filter keeps (SFZ `fil_type`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FilterKind {
    #[default]
    LowPass,
    HighPass,
    BandPass,
}

/// A region's filter (SFZ `cutoff`, `resonance`, `fil_type`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Filter {
    pub kind: FilterKind,
    /// 1, 2, 4 or 6 poles of 6 dB per octave each.
    pub poles: u8,
    pub cutoff_hz: f32,
    /// The peak at the cutoff, 0 to 40 dB.
    pub resonance_db: f32,
}

/// One playable zone of an instrument: a sample and the keys, velocities and playback settings
/// that select it.
#[derive(Clone, Debug, PartialEq)]
pub struct Region {
    /// The sample file, relative to the instrument, with `default_path` applied. SFZ's built-in
    /// generators (`*sine`, `*noise`, ...) are kept as written and name no file.
    pub sample: String,
    /// The lowest and highest MIDI key the region answers to (inclusive).
    pub key_low: u8,
    pub key_high: u8,
    /// The lowest and highest MIDI velocity the region answers to (inclusive).
    pub vel_low: u8,
    pub vel_high: u8,
    /// The MIDI key whose pitch the sample was recorded at.
    pub root_key: u8,
    /// Pitch offset in semitones (SFZ `transpose`).
    pub transpose: i8,
    /// Fine tuning in cents (SFZ `tune`).
    pub tune_cents: f32,
    /// Gain in dB (SFZ `volume`).
    pub volume_db: f32,
    /// Stereo position in percent, -100 (left) to 100 (right) (SFZ `pan`).
    pub pan_percent: f32,
    pub loop_mode: LoopMode,
    /// Loop bounds in sample frames, when the instrument names them.
    pub loop_start: Option<u32>,
    pub loop_end: Option<u32>,
    pub amp: AmpEnvelope,
    /// The envelope on the pitch (SFZ `pitcheg_*`) and on the filter's cutoff (`fileg_*`);
    /// `None` when its depth is nothing.
    pub pitch_eg: Option<ModEnvelope>,
    pub filter_eg: Option<ModEnvelope>,
    /// The LFOs on pitch (`pitchlfo_*`, depth in cents), level (`amplfo_*`, in dB) and cutoff
    /// (`fillfo_*`, in cents); `None` without a depth and a frequency.
    pub pitch_lfo: Option<Lfo>,
    pub amp_lfo: Option<Lfo>,
    pub filter_lfo: Option<Lfo>,
    /// Round robin (SFZ `seq_length`, `seq_position`): the region plays on every
    /// `seq_length`th note, when it is turn `seq_position` (1 to `seq_length`). 1 and 1 mean
    /// always.
    pub seq_length: u8,
    pub seq_position: u8,
    /// Choke groups (SFZ `group` and `off_by`): starting a region of group N silences the
    /// ones that are `off_by` N. 0 means none.
    pub group: u32,
    pub off_by: u32,
    /// Which `<group>` header the region is under, counting from 1; 0 when under none.
    pub header: u32,
    /// That header's name (SFZ `group_label`).
    pub label: Option<String>,
    /// `None` when the region names no `cutoff`: it then plays unfiltered.
    pub filter: Option<Filter>,
}

impl Region {
    /// Whether this region answers a note at `key` and `vel`.
    pub fn plays(&self, key: u8, vel: u8) -> bool {
        (self.key_low..=self.key_high).contains(&key)
            && (self.vel_low..=self.vel_high).contains(&vel)
    }
}

/// An instrument read from SFZ.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Instrument {
    pub regions: Vec<Region>,
}

/// Why an instrument could not be read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    /// The file is larger than [`MAX_FILE_BYTES`].
    TooLarge { limit: usize },
    /// The instrument defines more than [`MAX_REGIONS`] regions.
    TooManyRegions { limit: usize },
    /// The instrument contains more than [`MAX_OPCODES`] opcodes.
    TooManyOpcodes { limit: usize },
    /// A region names a sample path that would leave the instrument's directory.
    BadSamplePath { sample: String },
    /// A quoted value is missing its closing quote.
    UnterminatedQuote,
    /// The file is not UTF-8 text.
    NotUtf8,
    /// The file could not be read.
    Io(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooLarge { limit } => write!(f, "the instrument is larger than {limit} bytes"),
            Self::TooManyRegions { limit } => {
                write!(f, "the instrument has more than {limit} regions")
            }
            Self::TooManyOpcodes { limit } => {
                write!(f, "the instrument has more than {limit} opcodes")
            }
            Self::BadSamplePath { sample } => {
                write!(f, "the sample path leaves the instrument: {sample}")
            }
            Self::UnterminatedQuote => write!(f, "a quoted value has no closing quote"),
            Self::NotUtf8 => write!(f, "the instrument is not UTF-8 text"),
            Self::Io(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for Error {}

/// Reads an SFZ instrument from a file, refusing one larger than [`MAX_FILE_BYTES`] before it
/// is read.
pub fn load(path: &Path) -> Result<Instrument, Error> {
    let metadata =
        std::fs::metadata(path).map_err(|e| Error::Io(format!("{}: {e}", path.display())))?;
    if metadata.len() > MAX_FILE_BYTES as u64 {
        return Err(Error::TooLarge {
            limit: MAX_FILE_BYTES,
        });
    }
    // The metadata length is zero for devices and some special files, and a file can grow
    // after it is checked, so read at most one byte past the limit and judge the real size.
    let file =
        std::fs::File::open(path).map_err(|e| Error::Io(format!("{}: {e}", path.display())))?;
    let mut bytes = Vec::new();
    file.take(MAX_FILE_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| Error::Io(format!("{}: {e}", path.display())))?;
    if bytes.len() > MAX_FILE_BYTES {
        return Err(Error::TooLarge {
            limit: MAX_FILE_BYTES,
        });
    }
    parse_bytes(&bytes)
}

/// Reads an SFZ instrument from text already in memory.
pub fn parse(text: &str) -> Result<Instrument, Error> {
    parse_bytes(text.as_bytes())
}

/// Reads an SFZ instrument from bytes, enforcing [`MAX_FILE_BYTES`] and UTF-8.
pub fn parse_bytes(bytes: &[u8]) -> Result<Instrument, Error> {
    if bytes.len() > MAX_FILE_BYTES {
        return Err(Error::TooLarge {
            limit: MAX_FILE_BYTES,
        });
    }
    let text = std::str::from_utf8(bytes).map_err(|_| Error::NotUtf8)?;
    let mut parser = Parser::default();
    for line in text.lines() {
        let line = strip_comment(line).trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        for token in tokenize(line)? {
            if token.starts_with('<') && token.ends_with('>') {
                parser.begin(&token[1..token.len() - 1])?;
            } else if let Some((key, value)) = token.split_once('=') {
                parser.opcode(key, value)?;
            }
        }
    }
    parser.finish()?;
    Ok(Instrument {
        regions: parser.regions,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn load_refuses_a_file_over_the_limit() {
        let dir = std::env::temp_dir().join(format!("sfz-load-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let big = dir.join("big.sfz");
        let small = dir.join("small.sfz");
        let Ok(()) = std::fs::write(&big, vec![b' '; MAX_FILE_BYTES + 1]) else {
            panic!("the test file should be written");
        };
        let Ok(()) = std::fs::write(&small, "<region> sample=a.wav key=60") else {
            panic!("the test file should be written");
        };
        assert_eq!(
            load(&big),
            Err(Error::TooLarge {
                limit: MAX_FILE_BYTES
            })
        );
        assert!(load(&small).is_ok());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn groups_keep_their_label_and_filter() {
        let text = "<group> group_label=Soft cutoff=800 resonance=6\n\
                    <region> sample=a.wav\n\
                    <region> sample=b.wav cutoff=1600 fil_type=hpf_4p\n\
                    <group>\n<region> sample=c.wav";
        let Ok(i) = parse(text) else {
            panic!("parses");
        };
        let [a, b, c] = &i.regions[..] else {
            panic!("three regions");
        };
        assert_eq!((a.header, b.header, c.header), (1, 1, 2));
        assert_eq!(a.label.as_deref(), Some("Soft"));
        assert_eq!(c.label, None);
        let Some(fa) = a.filter else {
            panic!("a filter");
        };
        assert_eq!(
            (fa.kind, fa.poles, fa.cutoff_hz, fa.resonance_db),
            (FilterKind::LowPass, 2, 800.0, 6.0)
        );
        let Some(fb) = b.filter else {
            panic!("a filter");
        };
        assert_eq!(
            (fb.kind, fb.poles, fb.cutoff_hz),
            (FilterKind::HighPass, 4, 1600.0)
        );
        assert_eq!(c.filter, None);
    }

    #[test]
    fn a_second_global_does_not_inherit_the_old_group() {
        let text = "<global> volume=-6\n<group> pan=50\n<region> sample=a.wav\n\
                    <global>\n<region> sample=b.wav\n";
        let Ok(inst) = parse(text) else {
            panic!("the instrument should parse");
        };
        assert_eq!(inst.regions[0].pan_percent, 50.0);
        assert_eq!(inst.regions[1].pan_percent, 0.0);
        assert_eq!(inst.regions[1].volume_db, 0.0);
    }

    #[test]
    fn round_robin_and_choke_group_opcodes_are_read_with_defaults_and_inheritance() {
        let text = "<group> seq_length=3 group=2\n\
                    <region> sample=a.wav seq_position=1\n\
                    <region> sample=b.wav seq_position=2 off_by=7\n\
                    <group>\n<region> sample=c.wav\n\
                    <region> sample=d.wav seq_length=999 seq_position=0 group=-4\n";
        let Ok(inst) = parse(text) else {
            panic!("the instrument should parse");
        };
        let r = &inst.regions;
        assert_eq!(
            (r[0].seq_length, r[0].seq_position, r[0].group, r[0].off_by),
            (3, 1, 2, 0)
        );
        assert_eq!(
            (r[1].seq_length, r[1].seq_position, r[1].group, r[1].off_by),
            (3, 2, 2, 7)
        );
        // A new group starts from the defaults again: always, and in no choke group.
        assert_eq!((r[2].seq_length, r[2].seq_position, r[2].group), (1, 1, 0));
        // Silly numbers are put into range.
        assert_eq!(
            (r[3].seq_length, r[3].seq_position, r[3].group),
            (100, 1, 0)
        );
    }

    #[test]
    fn global_and_master_settings_reach_regions_without_the_levels_between() {
        let text = "<global> volume=-6 cutoff=900\n<region> sample=a.wav\n\
                    <group> pan=50\n<region> sample=b.wav\n\
                    <master> tune=5\n<region> sample=c.wav";
        let Ok(inst) = parse(text) else {
            panic!("the instrument should parse");
        };
        let r = &inst.regions;
        assert!(r.iter().all(|r| r.volume_db == -6.0 && r.filter.is_some()));
        assert_eq!(
            (r[0].pan_percent, r[1].pan_percent, r[2].pan_percent),
            (0.0, 50.0, 0.0)
        );
        assert_eq!((r[1].tune_cents, r[2].tune_cents), (0.0, 5.0));
    }
}
