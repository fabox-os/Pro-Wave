//! The parameters block: numbered 16-bit settings of the whole instrument (filter, envelopes,
//! LFOs, pitch bend…) and the modulation matrix built from them.
//!
//! The block holds a count, that many one-byte numbers and as many values; a newer file then
//! adds a second count and that many (two-byte number, value) pairs.

use std::collections::BTreeMap;

use crate::blocks::{read_u16, read_u32};
use crate::ByteOrder;

/// The most parameters read from each of the two lists.
const MAX_PARAMETERS: usize = 4096;

/// Parameter numbers.
pub mod id {
    pub const PITCH_BEND_UP: u16 = 0x03;
    /// Semitones down; -1 means the same as up.
    pub const PITCH_BEND_DOWN: u16 = 0x04;
    pub const VOICES: u16 = 0x05;
    pub const MASTER_VOLUME: u16 = 0x07;
    pub const COARSE_TUNE: u16 = 0x0e;
    pub const FINE_TUNE: u16 = 0x0f;
    pub const TRANSPOSE: u16 = 0x2d;
    pub const FILTER_ON: u16 = 0x2c;
    /// 0 to 3: low pass of 24, 18, 12 and 6 dB; 4: high pass; 5: band pass.
    pub const FILTER_TYPE: u16 = 0xf3;
    /// 0 to 1000.
    pub const FILTER_CUTOFF: u16 = 0x1e;
    /// 0 to 1000.
    pub const FILTER_RESONANCE: u16 = 0x1d;
    /// Older files only; 1000 is one octave per octave.
    pub const FILTER_KEY_TRACK: u16 = 0x2e;
    /// Rate, wave and fade of LFO 1, 2 and 3.
    pub const LFO_RATE: [u16; 3] = [0x3d, 0x3f, 0xa7];
    pub const LFO_WAVE: [u16; 3] = [0x3e, 0x40, 0x158];
    pub const LFO_FADE: [u16; 3] = [0x3c, 0x151, 0x157];
    /// Envelope 1 (volume) and 2: type (0 AD, 1 AR, 2 ADSR, 3 AHDSR, 4 DADSR, 5 DAHDSR),
    /// delay, attack (at the highest velocity), hold, decay, sustain (0 to 127) and release
    /// (times 0 to 127).
    pub const ENV_TYPE: [u16; 2] = [0x6b, 0x16a];
    pub const ENV_DELAY: [u16; 2] = [0x16d, 0x16c];
    pub const ENV_ATTACK: [u16; 2] = [0x52, 0x4c];
    pub const ENV_HOLD: [u16; 2] = [0x58, 0x38];
    pub const ENV_DECAY: [u16; 2] = [0x54, 0x4e];
    pub const ENV_SUSTAIN: [u16; 2] = [0x51, 0x4f];
    pub const ENV_RELEASE: [u16; 2] = [0x55, 0x50];
    /// The first number of the matrix's first row; a row is destination, source, via, amount
    /// at the via's lowest, amount at its highest and the via's inversion.
    pub const MATRIX: u16 = 0xad;
}

/// Modulation sources and destinations as the matrix numbers them.
pub mod modulation {
    pub const SOURCE_MOD_WHEEL: i16 = 1;
    pub const SOURCE_OFF: i16 = -1;
    pub const SOURCE_VELOCITY: i16 = -3;
    pub const SOURCE_KEY: i16 = -4;
    pub const SOURCE_LFO3: i16 = -10;
    pub const SOURCE_LFO2: i16 = -11;
    pub const SOURCE_LFO1: i16 = -12;
    pub const SOURCE_ENV1: i16 = -13;
    pub const SOURCE_ENV2: i16 = -14;
    pub const DEST_OFF: i16 = 0;
    pub const DEST_PITCH: i16 = 6;
    pub const DEST_CUTOFF: i16 = 8;
    pub const DEST_RESONANCE: i16 = 9;
    pub const DEST_VOLUME: i16 = 10;
    pub const DEST_PAN: i16 = 11;
    pub const DEST_LFO3_RATE: i16 = 18;
    pub const DEST_SAMPLE_START: i16 = 40;
}

/// Rows of the matrix.
pub const MATRIX_ROWS: usize = 11;

/// One row of the modulation matrix that is switched on and goes somewhere.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Modulator {
    pub source: i16,
    pub destination: i16,
    /// What scales the amount; [`modulation::SOURCE_OFF`] for nothing.
    pub via: i16,
    /// The amounts at the via's lowest and highest (-1000 to 1000); without a via, `low`
    /// counts.
    pub low: i16,
    pub high: i16,
    pub source_inverted: bool,
    pub via_inverted: bool,
}

/// The parameters of one instrument.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Parameters {
    values: BTreeMap<u16, i16>,
}

/// Parameters given one by one (a repeated number keeps its last value).
impl FromIterator<(u16, i16)> for Parameters {
    fn from_iter<I: IntoIterator<Item = (u16, i16)>>(values: I) -> Self {
        Self {
            values: values.into_iter().collect(),
        }
    }
}

impl Parameters {
    /// Whether the instrument had no parameters block.
    pub fn is_empty(&self) -> bool {
        self.values.is_empty()
    }

    /// The value of parameter `id`, when the file sets it.
    pub fn get(&self, id: u16) -> Option<i16> {
        self.values.get(&id).copied()
    }

    /// The value of parameter `id`, or `default`.
    pub fn or(&self, id: u16, default: i16) -> i16 {
        self.get(id).unwrap_or(default)
    }

    /// Adds what a parameters block holds; a short or odd block gives what fits.
    pub(crate) fn read(&mut self, data: &[u8], order: ByteOrder) {
        if data.len() < 4 {
            return;
        }
        let count = (read_u32(data, 0, order) as usize).min(MAX_PARAMETERS);
        let values = 4 + count;
        let end = values + 2 * count;
        if end > data.len() {
            return;
        }
        for i in 0..count {
            let id = u16::from(data[4 + i]);
            if id != 0 {
                let value = read_u16(data, values + 2 * i, order) as i16;
                self.values.insert(id, value);
            }
        }
        if data.len() - end < 4 {
            return;
        }
        let more = (read_u32(data, end, order) as usize)
            .min(MAX_PARAMETERS)
            .min((data.len() - end - 4) / 4);
        for i in 0..more {
            let at = end + 4 + 4 * i;
            let id = read_u16(data, at, order);
            if id != 0 {
                self.values.insert(id, read_u16(data, at + 2, order) as i16);
            }
        }
    }

    /// The rows of the matrix that are on, in order.
    pub fn modulators(&self) -> Vec<Modulator> {
        (0..MATRIX_ROWS as u16)
            .filter_map(|row| {
                // Ten rows of six numbers, then the eleventh far from them; the switches for
                // source inversion and bypass are lists of their own.
                let (base, invert, bypass, via_invert) = if row < 10 {
                    let base = id::MATRIX + 6 * row;
                    (base, 0xe9 + row, 0xf4 + row, base + 5)
                } else {
                    (0x19b, 0x1a0, 0x1a2, 0x1a1)
                };
                let destination = self.get(base)?;
                let source = self.get(base + 1)?;
                let off = destination == modulation::DEST_OFF || source == modulation::SOURCE_OFF;
                if off || self.or(bypass, 0) != 0 {
                    return None;
                }
                Some(Modulator {
                    source,
                    destination,
                    via: self.or(base + 2, modulation::SOURCE_OFF),
                    low: self.or(base + 3, 0),
                    high: self.or(base + 4, 0),
                    source_inverted: self.or(invert, 0) != 0,
                    via_inverted: self.or(via_invert, 0) != 0,
                })
            })
            .collect()
    }
}
