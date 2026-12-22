//! WAVE files (16 and 24 bit integer, 32 bit float), and their 64-bit form BW64/RF64
//! (ITU-R BS.2088) for files over 4 GB. Extra chunks go before the sample data.
use crate::dither::Dither;
use crate::part::write_then_rename;
use crate::pcm::{write_data, Audio, Resolution};
use std::io::{self, Write};
use std::path::Path;

/// A chunk besides `fmt ` and `data`: its four-letter name and its contents.
pub type Chunk<'a> = (&'a [u8; 4], Vec<u8>);

/// The most a 32-bit RIFF size field holds before the 64-bit form is needed.
pub(crate) const RIFF_LIMIT: u64 = u32::MAX as u64 - 8;

fn chunk_len(data: u64) -> u64 {
    8 + data + (data & 1)
}

/// What the header of a WAVE file says about its sample data.
#[derive(Clone, Copy)]
pub(crate) struct Layout {
    pub channels: u16,
    pub sample_rate: u32,
    pub resolution: Resolution,
    pub frames: u64,
}

impl Layout {
    pub(crate) fn data_len(&self) -> u64 {
        self.frames * u64::from(self.channels) * self.resolution.bytes() as u64
    }

    fn fmt_chunk(&self) -> Vec<u8> {
        let float = self.resolution == Resolution::Float32;
        let block = self.channels * self.resolution.bytes() as u16;
        let mut b = Vec::with_capacity(18);
        b.extend_from_slice(&if float { 3u16 } else { 1 }.to_le_bytes());
        b.extend_from_slice(&self.channels.to_le_bytes());
        b.extend_from_slice(&self.sample_rate.to_le_bytes());
        b.extend_from_slice(&(self.sample_rate * u32::from(block)).to_le_bytes());
        b.extend_from_slice(&block.to_le_bytes());
        b.extend_from_slice(&(self.resolution.bits() as u16).to_le_bytes());
        if float {
            b.extend_from_slice(&0u16.to_le_bytes());
        }
        b
    }
}

fn put(out: &mut impl Write, id: &[u8; 4], size: u32, body: &[u8]) -> io::Result<()> {
    out.write_all(id)?;
    out.write_all(&size.to_le_bytes())?;
    out.write_all(body)?;
    if body.len() % 2 == 1 {
        out.write_all(&[0])?;
    }
    Ok(())
}

/// Writes everything up to the first sample. The caller writes [`Layout::data_len`] bytes and a
/// pad byte when that is odd. `limit` is the size over which the 64-bit form is used.
fn write_header(
    out: &mut impl Write,
    layout: &Layout,
    chunks: &[Chunk],
    limit: u64,
) -> io::Result<()> {
    let data = layout.data_len();
    let fmt = layout.fmt_chunk();
    let extra: u64 = chunks.iter().map(|(_, b)| chunk_len(b.len() as u64)).sum();
    let float = layout.resolution == Resolution::Float32;
    let fact = if float { 12 } else { 0 };
    let size = 4 + chunk_len(fmt.len() as u64) + fact + extra + chunk_len(data);
    let large = size > limit;
    if large {
        out.write_all(b"BW64")?;
        out.write_all(&u32::MAX.to_le_bytes())?;
        out.write_all(b"WAVE")?;
        // ds64: the riff, data and "sample count" sizes, and an empty table.
        let mut ds64 = Vec::with_capacity(28);
        ds64.extend_from_slice(&(size + chunk_len(28)).to_le_bytes());
        ds64.extend_from_slice(&data.to_le_bytes());
        ds64.extend_from_slice(&layout.frames.to_le_bytes());
        ds64.extend_from_slice(&0u32.to_le_bytes());
        put(out, b"ds64", 28, &ds64)?;
    } else {
        out.write_all(b"RIFF")?;
        out.write_all(&(size as u32).to_le_bytes())?;
        out.write_all(b"WAVE")?;
    }
    put(out, b"fmt ", fmt.len() as u32, &fmt)?;
    if float {
        let frames = u32::try_from(layout.frames).unwrap_or(u32::MAX);
        put(out, b"fact", 4, &frames.to_le_bytes())?;
    }
    for (id, body) in chunks {
        let len = u32::try_from(body.len()).map_err(|_| io::Error::other("a chunk is too long"))?;
        put(out, id, len, body)?;
    }
    out.write_all(b"data")?;
    let declared = if large { u32::MAX } else { data as u32 };
    out.write_all(&declared.to_le_bytes())
}

/// [`write_header`] with the limit of the 32-bit form.
pub(crate) fn header(out: &mut impl Write, layout: &Layout, chunks: &[Chunk]) -> io::Result<()> {
    write_header(out, layout, chunks, RIFF_LIMIT)
}

/// Writes `audio` to `path` with the extra `chunks`.
pub fn write(
    path: &Path,
    audio: &Audio,
    resolution: Resolution,
    dither: Dither,
    chunks: &[Chunk],
) -> io::Result<()> {
    write_then_rename(path, |out| {
        write_to(out, audio, resolution, dither, chunks, RIFF_LIMIT)
    })
}

pub(crate) fn write_to(
    out: &mut impl Write,
    audio: &Audio,
    resolution: Resolution,
    dither: Dither,
    chunks: &[Chunk],
    limit: u64,
) -> io::Result<()> {
    audio.check()?;
    let layout = Layout {
        channels: audio.channels,
        sample_rate: audio.sample_rate,
        resolution,
        frames: audio.frames(),
    };
    write_header(out, &layout, chunks, limit)?;
    write_data(out, audio, resolution, dither, false)?;
    if layout.data_len() % 2 == 1 {
        out.write_all(&[0])?;
    }
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn chunks(bytes: &[u8]) -> Vec<(String, usize)> {
        let mut at = 12;
        let mut found = Vec::new();
        while at + 8 <= bytes.len() {
            let id = String::from_utf8_lossy(&bytes[at..at + 4]).into_owned();
            let mut len = u32::from_le_bytes(bytes[at + 4..at + 8].try_into().unwrap()) as usize;
            if len == u32::MAX as usize {
                len = bytes.len() - at - 8;
            }
            found.push((id, len));
            at += 8 + len + (len & 1);
        }
        found
    }

    #[test]
    fn sizes_and_padding_add_up_for_an_odd_number_of_bytes() {
        let samples = [0.5f32, -0.5, 0.25];
        let audio = Audio {
            samples: &samples,
            channels: 1,
            sample_rate: 44_100,
            first_channel: 0,
        };
        let mut out = Vec::new();
        let extra = [(b"test", vec![1, 2, 3])];
        write_to(
            &mut out,
            &audio,
            Resolution::Int24,
            Dither::None,
            &extra,
            RIFF_LIMIT,
        )
        .unwrap();
        assert_eq!(&out[..4], b"RIFF");
        let riff = u32::from_le_bytes(out[4..8].try_into().unwrap()) as usize;
        assert_eq!(riff + 8, out.len());
        assert_eq!(
            chunks(&out),
            [("fmt ".into(), 16), ("test".into(), 3), ("data".into(), 9)]
        );
        let data = &out[out.len() - 10..out.len() - 1];
        assert_eq!(&data[..3], &[0, 0, 0x40], "0.5 in 24 bits");
    }

    #[test]
    fn a_long_file_uses_the_64_bit_form() {
        let samples = vec![0.0f32; 64];
        let audio = Audio::stereo(&samples, 48_000);
        let mut out = Vec::new();
        write_to(&mut out, &audio, Resolution::Int16, Dither::None, &[], 16).unwrap();
        assert_eq!(&out[..4], b"BW64");
        assert_eq!(chunks(&out)[0], ("ds64".into(), 28));
        let riff = u64::from_le_bytes(out[20..28].try_into().unwrap());
        assert_eq!(riff + 8, out.len() as u64);
        let data = u64::from_le_bytes(out[28..36].try_into().unwrap());
        assert_eq!(data, 128);
    }
}
