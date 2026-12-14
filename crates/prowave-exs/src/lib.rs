//! EXS24 instrument reading: the Logic-format half of the Sampler's import (Logic Pro's
//! Sampler, the EXS24 successor, opens `.exs` instruments; this reader supplies the zones,
//! groups and sample references an importer needs).
//!
//! An `.exs` file is a sequence of 84-byte-header blocks: the instrument header, zones,
//! groups, sample references and metadata blocks (parameters, tagged records, binary
//! plists) that carry no zone data. Byte 0 gives the byte order (1 little, 0 big), byte 3
//! carries the block type in its low nibble (with 0x40/0x80 variant flags), and bytes
//! 16..20 carry the `TBOS`/`JBOS` (little) or `SOBT`/`SOBJ` (big) magic. The walk follows
//! ConvertWithMoss's EXS24Block reader (the reverse-engineered reference this layout comes
//! from); unknown block types are skipped by their declared size, blocks may carry
//! trailing padding the walk resyncs over, and payloads may omit the later optional
//! fields (a sample's `fileName`, a group's round-robin extension).
//!
//! Instruments are untrusted input, so the reader caps the file, block, zone, group and sample
//! counts and refuses blocks whose declared size runs past the end of the file. A sample
//! reference in EXS is normally an absolute path; the reader never opens it, returns it as
//! written, and exposes [`Sample::file_name_is_safe`] so an importer can resolve the bare file
//! name inside the instrument's own directory instead.
#![deny(clippy::unwrap_used, clippy::expect_used)]

use std::fmt;
use std::path::Path;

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

/// Every block starts with this header; the block's data follows it.
const BLOCK_HEADER: usize = 84;
/// The documented zone data size.
const ZONE_BYTES: usize = 96;
/// A group payload without its round-robin extension (through `enableByNoteValue`).
const GROUP_CORE_BYTES: usize = 76;
/// A sample payload through its `filePath` field; `fileName` follows when present.
const SAMPLE_MIN_BYTES: usize = 336;

/// Block types: byte 3 of the header, low nibble (ConvertWithMoss `EXS24Block`).
const TYPE_INSTRUMENT: u8 = 0;
const TYPE_ZONE: u8 = 1;
const TYPE_GROUP: u8 = 2;
const TYPE_SAMPLE: u8 = 3;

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
    /// The lowest and highest MIDI velocity the zone answers to (inclusive).
    pub vel_low: u8,
    pub vel_high: u8,
    /// The MIDI key whose pitch the sample was recorded at.
    pub root_key: u8,
    /// Fine tuning in cents, and coarse tuning in semitones.
    pub fine_tuning: i8,
    pub coarse_tuning: i8,
    /// Stereo position (-64 left to +63 right) and volume adjust, as EXS stores them.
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

/// A group: settings shared by zones, including round-robin and exclusive grouping.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Group {
    pub volume: u8,
    pub pan: u8,
    /// Voices the group may play; 0 means unlimited.
    pub polyphony: u8,
    pub exclusive: u8,
    pub vel_low: u8,
    pub vel_high: u8,
    /// Release-trigger time in milliseconds.
    pub release_trigger_time: u16,
    /// Round-robin position, when the group has one.
    pub round_robin_position: Option<u32>,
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
    /// A block has a signature this reader does not know.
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
    if bytes.len() > MAX_FILE_BYTES {
        return Err(Error::TooLarge {
            limit: MAX_FILE_BYTES,
        });
    }
    let (order, strict) = detect(bytes)?;
    let mut instrument = Instrument {
        name: String::new(),
        byte_order: order,
        zones: Vec::new(),
        groups: Vec::new(),
        samples: Vec::new(),
    };
    let mut offset = 0;
    let mut blocks = 0;
    let mut seen_instrument = false;
    while offset < bytes.len() {
        let remaining = bytes.len() - offset;
        if remaining < BLOCK_HEADER {
            // Too short for a header: trailing padding in a magic-checked file is fine
            // once the instrument was read; anything else is a truncated block.
            if strict && seen_instrument {
                break;
            }
            return Err(Error::Truncated);
        }
        if strict && !magic_at(bytes, offset, order) {
            // Real files occasionally carry padding between blocks: resync on the magic.
            match resync(bytes, offset + 1, order) {
                Some(next) => {
                    offset = next;
                    continue;
                }
                None => {
                    if seen_instrument {
                        break;
                    }
                    return Err(Error::BadSignature {
                        signature: read_u32(bytes, offset, order),
                    });
                }
            }
        }
        let block_type = bytes[offset + 3] & 0x0F;
        if blocks == 0 && block_type != TYPE_INSTRUMENT {
            return Err(Error::NotExs);
        }
        let total = block_total(bytes, offset, order).ok_or(Error::Truncated)?;
        if total > remaining {
            if strict && seen_instrument && !is_known_type(block_type) {
                // A truncated trailing metadata block (e.g. a plist) loses no zones.
                break;
            }
            return Err(Error::Truncated);
        }
        let data = &bytes[offset + BLOCK_HEADER..offset + total];
        match block_type {
            TYPE_INSTRUMENT => {
                if !seen_instrument {
                    instrument.name = text(&bytes[offset + 20..offset + BLOCK_HEADER]);
                    seen_instrument = true;
                }
            }
            TYPE_ZONE => {
                instrument.zones.push(parse_zone(data, order)?);
                if instrument.zones.len() > MAX_ZONES {
                    return Err(Error::TooManyZones { limit: MAX_ZONES });
                }
            }
            TYPE_GROUP => {
                instrument.groups.push(parse_group(data, order)?);
                if instrument.groups.len() > MAX_GROUPS {
                    return Err(Error::TooManyGroups { limit: MAX_GROUPS });
                }
            }
            TYPE_SAMPLE => {
                let name = text(&bytes[offset + 20..offset + BLOCK_HEADER]);
                instrument.samples.push(parse_sample(data, order, name)?);
                if instrument.samples.len() > MAX_SAMPLES {
                    return Err(Error::TooManySamples { limit: MAX_SAMPLES });
                }
            }
            // Parameters, tagged records, binary plists and anything else carry no
            // zone data this reader needs: skip them by their declared size.
            _ => {}
        }
        blocks += 1;
        if blocks > MAX_BLOCKS {
            return Err(Error::TooManyBlocks { limit: MAX_BLOCKS });
        }
        offset += total;
    }
    for zone in &mut instrument.zones {
        if zone
            .group
            .is_some_and(|index| index >= instrument.groups.len())
        {
            zone.group = None;
        }
        if zone
            .sample
            .is_some_and(|index| index >= instrument.samples.len())
        {
            zone.sample = None;
        }
    }
    Ok(instrument)
}

/// Whether `block_type` turns into instrument data; everything else is metadata to skip.
fn is_known_type(block_type: u8) -> bool {
    matches!(
        block_type,
        TYPE_INSTRUMENT | TYPE_ZONE | TYPE_GROUP | TYPE_SAMPLE
    )
}

/// Whether the 4 magic bytes of the block at `offset` match the file's byte order:
/// `TBOS`/`JBOS` little-endian, `SOBT`/`SOBJ` big-endian (ConvertWithMoss EXS24Block).
fn magic_at(bytes: &[u8], offset: usize, order: ByteOrder) -> bool {
    match &bytes[offset + 16..offset + 20] {
        b"TBOS" | b"JBOS" => order == ByteOrder::Little,
        b"SOBT" | b"SOBJ" => order == ByteOrder::Big,
        _ => false,
    }
}

/// The next offset at or after `from` whose block header carries the magic, if any.
fn resync(bytes: &[u8], from: usize, order: ByteOrder) -> Option<usize> {
    let mut at = from;
    while at + BLOCK_HEADER <= bytes.len() {
        if magic_at(bytes, at, order) {
            return Some(at);
        }
        at += 1;
    }
    None
}

/// The total size of the block at `offset` (header + data), with the big-endian
/// variant's size-flag bit (set alongside the 0x80 type flag) masked out.
fn block_total(bytes: &[u8], offset: usize, order: ByteOrder) -> Option<usize> {
    let mut size = read_u32(bytes, offset + 4, order) as usize;
    if bytes[offset + 3] & 0x80 != 0 {
        size &= 0x7FFF;
    }
    BLOCK_HEADER.checked_add(size)
}

/// The byte order of the file, and whether it is a strict (magic-checked) EXS file.
/// A real file says so itself: byte 0 is 1 (little) or 0 (big) and the first block
/// carries the matching magic (ConvertWithMoss EXS24Block). Files without the magic
/// (some writers omit it) fall back to walking the first blocks in each order: a size
/// read in the wrong order is enormous and runs past the file. Little wins a tie.
fn detect(bytes: &[u8]) -> Result<(ByteOrder, bool), Error> {
    if bytes.len() < BLOCK_HEADER {
        return Err(Error::NotExs);
    }
    match (
        bytes[0],
        magic_at(bytes, 0, ByteOrder::Little),
        magic_at(bytes, 0, ByteOrder::Big),
    ) {
        (1, true, _) => return Ok((ByteOrder::Little, true)),
        (0, _, true) => return Ok((ByteOrder::Big, true)),
        _ => {}
    }
    let little = plausible(bytes, ByteOrder::Little);
    let big = plausible(bytes, ByteOrder::Big);
    match (little, big) {
        (false, false) => Err(Error::NotExs),
        (false, true) => Ok((ByteOrder::Big, false)),
        (true, _) => Ok((ByteOrder::Little, false)),
    }
}

/// Whether the first (and, when present, second) block can be walked in `order`: the
/// first block is an instrument block, and the declared sizes stay inside the file.
fn plausible(bytes: &[u8], order: ByteOrder) -> bool {
    if bytes.len() < BLOCK_HEADER || bytes[3] & 0x0F != TYPE_INSTRUMENT {
        return false;
    }
    let total = match block_total(bytes, 0, order) {
        Some(total) if total <= bytes.len() => total,
        _ => return false,
    };
    if total == bytes.len() || bytes.len() - total < BLOCK_HEADER {
        return true;
    }
    match block_total(bytes, total, order) {
        Some(second) => second <= bytes.len() - total,
        None => false,
    }
}

fn parse_zone(data: &[u8], order: ByteOrder) -> Result<Zone, Error> {
    if data.len() < ZONE_BYTES {
        return Err(Error::Truncated);
    }
    let flags = data[0];
    let (key_low, key_high) = order_range((data[6], data[7]));
    let (vel_low, vel_high) = order_range((data[9], data[10]));
    let group = match read_i32(data, 88, order) {
        index if index < 0 => None,
        index => Some(index as usize),
    };
    Ok(Zone {
        key_low,
        key_high,
        vel_low,
        vel_high,
        root_key: data[1],
        fine_tuning: data[2] as i8,
        coarse_tuning: data[80] as i8,
        pan: data[3] as i8,
        volume_adjust: data[4] as i8,
        one_shot: flags & 0b001 != 0,
        // Bit 1 is `!pitch`: clear means the sample follows the note's pitch.
        pitch_tracking: flags & 0b010 == 0,
        reverse: flags & 0b100 != 0,
        sample_start: read_u32(data, 12, order),
        sample_end: read_u32(data, 16, order),
        loop_start: read_u32(data, 20, order),
        loop_end: read_u32(data, 24, order),
        loop_enabled: data[33] & 0b001 != 0,
        loop_equal_power: data[33] & 0b010 != 0,
        loop_play_to_end_on_release: data[33] & 0b100 != 0,
        loop_direction: match data[34] {
            1 => LoopDirection::Backward,
            2 => LoopDirection::PingPong,
            _ => LoopDirection::Forward,
        },
        group,
        sample: Some(read_u32(data, 92, order) as usize),
    })
}

fn parse_group(data: &[u8], order: ByteOrder) -> Result<Group, Error> {
    if data.len() < GROUP_CORE_BYTES {
        return Err(Error::Truncated);
    }
    let (vel_low, vel_high) = order_range((data[5], data[6]));
    // The round-robin extension (from byte 80) is absent in older files; the defaults
    // match ConvertWithMoss (no round robin, whole keyboard).
    let round_robin_position = if data.len() >= 84 {
        let position = read_i32(data, 80, order);
        (position >= 0).then_some(position as u32)
    } else {
        None
    };
    Ok(Group {
        volume: data[0],
        pan: data[1],
        polyphony: data[2],
        exclusive: data[4],
        vel_low,
        vel_high,
        release_trigger_time: read_u16(data, 16, order),
        round_robin_position,
        start_note: if data.len() > 88 { data[88] } else { 0 },
        end_note: if data.len() > 89 { data[89] } else { 127 },
    })
}

fn parse_sample(data: &[u8], order: ByteOrder, name: String) -> Result<Sample, Error> {
    if data.len() < SAMPLE_MIN_BYTES {
        return Err(Error::Truncated);
    }
    // Files without the trailing `fileName` field (and fields left blank) fall back to
    // the block name, as ConvertWithMoss does: the name is what the importer resolves.
    let named = if data.len() > 336 {
        text(&data[336..])
    } else {
        String::new()
    };
    let file_name = if named.is_empty() {
        name.clone()
    } else {
        named
    };
    Ok(Sample {
        name,
        length: read_u32(data, 4, order),
        sample_rate: read_u32(data, 8, order),
        bit_depth: read_u32(data, 12, order),
        channels: read_u32(data, 16, order),
        file_type: text(&data[28..32]),
        file_path: text(&data[80..80 + 256]),
        file_name,
    })
}

/// Swaps a range whose ends are the wrong way round, as a malformed instrument may have them.
fn order_range((low, high): (u8, u8)) -> (u8, u8) {
    if low <= high {
        (low, high)
    } else {
        (high, low)
    }
}

/// A block string: NUL-terminated UTF-8, decoded lossily so a bad byte does not lose the name.
fn text(bytes: &[u8]) -> String {
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    String::from_utf8_lossy(&bytes[..end])
        .trim_end()
        .to_string()
}

/// Reads a `u32`; the caller checks that the four bytes are in range.
fn read_u32(bytes: &[u8], at: usize, order: ByteOrder) -> u32 {
    let b = [bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]];
    match order {
        ByteOrder::Little => u32::from_le_bytes(b),
        ByteOrder::Big => u32::from_be_bytes(b),
    }
}

fn read_u16(bytes: &[u8], at: usize, order: ByteOrder) -> u16 {
    let b = [bytes[at], bytes[at + 1]];
    match order {
        ByteOrder::Little => u16::from_le_bytes(b),
        ByteOrder::Big => u16::from_be_bytes(b),
    }
}

fn read_i32(bytes: &[u8], at: usize, order: ByteOrder) -> i32 {
    read_u32(bytes, at, order) as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn block_type_lives_in_the_low_nibble_of_byte_3() {
        // Plain types and the 0x40/0x80 flagged variants decode alike.
        for (type_byte, expected) in [
            (0x00, TYPE_INSTRUMENT),
            (0x01, TYPE_ZONE),
            (0x42, TYPE_GROUP),
            (0x83, TYPE_SAMPLE),
            (0x0A, 10), // a binary-plist sampler-layout block: skipped, not an error
            (0x4B, 11), // a binary-plist macOS block: skipped, not an error
        ] {
            assert_eq!(type_byte & 0x0F, expected, "type byte {type_byte:#04x}");
        }
    }

    #[test]
    fn the_big_endian_size_flag_bit_is_masked_out() {
        // A big-endian block flags its type byte with 0x80 and sets bit 15 of the size.
        let mut bytes = vec![0u8; 200];
        bytes[3] = 0x81;
        bytes[4..8].copy_from_slice(&0x8000_002Au32.to_be_bytes());
        assert_eq!(block_total(&bytes, 0, ByteOrder::Big), Some(84 + 42));
        // Without the flag the same bits are a plain enormous size.
        bytes[3] = 0x01;
        assert_eq!(
            block_total(&bytes, 0, ByteOrder::Big),
            Some(84 + 0x8000_002Ausize)
        );
    }

    #[test]
    fn magic_files_are_detected_strictly() {
        let mut little = vec![0u8; BLOCK_HEADER];
        little[0] = 1;
        little[3] = TYPE_INSTRUMENT;
        little[16..20].copy_from_slice(b"TBOS");
        assert_eq!(detect(&little), Ok((ByteOrder::Little, true)));

        let mut big = vec![0u8; BLOCK_HEADER];
        big[3] = 0x80;
        big[16..20].copy_from_slice(b"SOBT");
        assert_eq!(detect(&big), Ok((ByteOrder::Big, true)));
    }

    #[test]
    fn reversed_ranges_are_ordered() {
        assert_eq!(order_range((48, 36)), (36, 48));
        assert_eq!(order_range((36, 48)), (36, 48));
    }

    #[test]
    fn text_stops_at_a_nul_and_survives_bad_utf8() {
        assert_eq!(text(b"Kick\0rest"), "Kick");
        assert_eq!(text(b"A\xffB"), "A\u{fffd}B");
    }
}
