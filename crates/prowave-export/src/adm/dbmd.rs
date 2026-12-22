//! The `dbmd` chunk as EBU Tech 3285 Supplement 6 describes it: a version, then segments of an
//! id, a size, a payload and a checksum, ended by a zero id. Only the Audio Info segment
//! (id 8) is written.

use std::io::{self, Write};

/// The version of the description the chunk follows: 1.0.0.6.
const VERSION: u32 = 0x0100_0006;
/// The Audio Info segment's id and the size of its payload.
const AUDIO_INFO: u8 = 8;
const PAYLOAD: usize = 70;
/// A value that is not given: a float whose exponent bits are all set.
const NO_VALUE: [u8; 4] = [0xFF; 4];
/// The data type code of PCM (SMPTE 338M's table, with the supplement's additions).
const ORIGIN_PCM: u8 = 34;
/// Version, one segment with its id, size and checksum, the end mark and the padding.
const BODY: usize = 4 + 1 + 2 + PAYLOAD + 1 + 1;
/// The size of the chunk's body, kept even.
pub(super) const LEN: u64 = (BODY + BODY % 2) as u64;

/// The two's complement of the size and the payload bytes, added up in eight bits.
fn checksum(payload: &[u8]) -> u8 {
    payload
        .iter()
        .fold(payload.len() as u8, |sum, b| sum.wrapping_add(*b))
        .wrapping_neg()
}

fn audio_info(peak: f32, created: u64) -> [u8; PAYLOAD] {
    let mut p = [0; PAYLOAD];
    let level = if peak > 0.0 {
        (20.0 * peak.log10()).to_le_bytes()
    } else {
        NO_VALUE
    };
    // Programme id 0, then where the samples came from.
    p[1] = ORIGIN_PCM;
    p[2..6].copy_from_slice(&level);
    // The second programme's peak, both true peaks and both dialogue loudnesses.
    for at in [6, 10, 14, 18, 22] {
        p[at..at + 4].copy_from_slice(&NO_VALUE);
    }
    // Speech content and the last operation are unknown (0). Made and changed now.
    p[32..40].copy_from_slice(&created.to_le_bytes());
    p[40..48].copy_from_slice(&created.to_le_bytes());
    p
}

/// Writes the whole chunk. `peak` is the largest sample of the file.
pub(super) fn write(out: &mut dyn Write, peak: f32, created: u64) -> io::Result<()> {
    let payload = audio_info(peak, created);
    let mut body = Vec::with_capacity(LEN as usize);
    body.extend(VERSION.to_le_bytes());
    body.push(AUDIO_INFO);
    body.extend((PAYLOAD as u16).to_le_bytes());
    body.extend(payload);
    body.push(checksum(&payload));
    body.push(0);
    body.resize(LEN as usize, 0);
    out.write_all(b"dbmd")?;
    out.write_all(&(LEN as u32).to_le_bytes())?;
    out.write_all(&body)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_segment_adds_up_to_zero_with_its_checksum() {
        let mut out = Vec::new();
        write(&mut out, 0.5, 1_800_000_000).unwrap_or_default();
        assert_eq!(&out[..4], b"dbmd");
        assert_eq!(out.len() as u64, 8 + LEN);
        assert_eq!(&out[8..12], &[6, 0, 0, 1]);
        assert_eq!(&out[12..15], &[8, 70, 0]);
        let sum = out[15..15 + PAYLOAD + 1]
            .iter()
            .fold(PAYLOAD as u8, |s, b| s.wrapping_add(*b));
        assert_eq!(sum, 0);
        assert_eq!(out[15 + PAYLOAD + 1], 0);
        let db = f32::from_le_bytes([out[17], out[18], out[19], out[20]]);
        assert!((db + 6.0206).abs() < 1e-3);
    }
}
