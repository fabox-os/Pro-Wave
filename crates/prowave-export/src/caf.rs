//! Core Audio Format files (Apple's CAF specification), linear PCM.
use crate::dither::Dither;
use crate::part::write_then_rename;
use crate::pcm::{write_data, Audio, Resolution};
use std::io::{self, Write};
use std::path::Path;

/// `kCAFLinearPCMFormatFlagIsFloat` and `…IsLittleEndian`.
const FLOAT: u32 = 1;
const LITTLE_ENDIAN: u32 = 2;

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
    let frame = u32::from(audio.channels) * resolution.bytes() as u32;
    let flags = LITTLE_ENDIAN | if float { FLOAT } else { 0 };
    out.write_all(b"caff")?;
    out.write_all(&1u16.to_be_bytes())?;
    out.write_all(&0u16.to_be_bytes())?;
    out.write_all(b"desc")?;
    out.write_all(&32i64.to_be_bytes())?;
    out.write_all(&f64::from(audio.sample_rate).to_be_bytes())?;
    out.write_all(b"lpcm")?;
    for field in [
        flags,
        frame,
        1,
        u32::from(audio.channels),
        resolution.bits(),
    ] {
        out.write_all(&field.to_be_bytes())?;
    }
    out.write_all(b"data")?;
    // The data chunk starts with an edit count.
    out.write_all(&((audio.data_len(resolution) + 4) as i64).to_be_bytes())?;
    out.write_all(&0u32.to_be_bytes())?;
    write_data(out, audio, resolution, dither, false)
}
