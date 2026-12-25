//! AIFF files for 16 and 24 bits, and AIFF-C (`fl32`) for 32 bit float.
use crate::dither::Dither;
use crate::part::write_then_rename;
use crate::pcm::{write_data, Audio, Resolution};
use std::io::{self, Write};
use std::path::Path;

/// The sample rate as the 80-bit extended number AIFF stores it in.
fn extended(value: u32) -> [u8; 10] {
    let mut out = [0; 10];
    if value == 0 {
        return out;
    }
    let shift = value.leading_zeros();
    let exponent = 16383 + 31 - shift as u16;
    out[..2].copy_from_slice(&exponent.to_be_bytes());
    out[2..6].copy_from_slice(&(value << shift).to_be_bytes());
    out
}

fn chunk(out: &mut Vec<u8>, id: &[u8; 4], body: &[u8]) {
    out.extend_from_slice(id);
    out.extend_from_slice(&(body.len() as u32).to_be_bytes());
    out.extend_from_slice(body);
    if body.len() % 2 == 1 {
        out.push(0);
    }
}

pub fn write(path: &Path, audio: &Audio, resolution: Resolution, dither: Dither) -> io::Result<()> {
    audio.check()?;
    write_then_rename(path, |out| write_to(out, audio, resolution, dither))
}

/// The bytes of the file, into any writer.
pub(crate) fn write_to(
    out: &mut impl Write,
    audio: &Audio,
    resolution: Resolution,
    dither: Dither,
) -> io::Result<()> {
    audio.check()?;
    let float = resolution == Resolution::Float32;
    let data = audio.data_len(resolution);
    let too_long = || io::Error::other("too long for an AIFF file");
    let frames = u32::try_from(audio.frames()).map_err(|_| too_long())?;
    let mut head = Vec::new();
    if float {
        // The version of AIFF-C.
        chunk(&mut head, b"FVER", &0xA280_5140u32.to_be_bytes());
    }
    let mut comm = Vec::new();
    comm.extend_from_slice(&audio.channels.to_be_bytes());
    comm.extend_from_slice(&frames.to_be_bytes());
    comm.extend_from_slice(&(resolution.bits() as u16).to_be_bytes());
    comm.extend_from_slice(&extended(audio.sample_rate));
    if float {
        comm.extend_from_slice(b"fl32");
        // A counted string, padded to an even length: "Float".
        comm.extend_from_slice(b"\x05Float");
    }
    chunk(&mut head, b"COMM", &comm);
    // SSND: its offset and block size fields, then the samples.
    let ssnd = data + 8;
    let form = 4 + head.len() as u64 + 8 + ssnd + (ssnd & 1);
    let form = u32::try_from(form).map_err(|_| too_long())?;
    out.write_all(b"FORM")?;
    out.write_all(&form.to_be_bytes())?;
    out.write_all(if float { b"AIFC" } else { b"AIFF" })?;
    out.write_all(&head)?;
    out.write_all(b"SSND")?;
    out.write_all(&(ssnd as u32).to_be_bytes())?;
    out.write_all(&[0; 8])?;
    write_data(out, audio, resolution, dither, true)?;
    if ssnd % 2 == 1 {
        out.write_all(&[0])?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sample_rates_as_80_bit_numbers() {
        // From the AIFF-C specification: 44100 Hz and 48000 Hz.
        assert_eq!(extended(44_100), [0x40, 0x0E, 0xAC, 0x44, 0, 0, 0, 0, 0, 0]);
        assert_eq!(extended(48_000), [0x40, 0x0E, 0xBB, 0x80, 0, 0, 0, 0, 0, 0]);
    }
}
