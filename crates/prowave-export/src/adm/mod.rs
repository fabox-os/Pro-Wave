//! ADM Broadcast Wave files: a BW64/WAVE file (ITU-R BS.2088) whose `axml` chunk describes what
//! its channels are with the Audio Definition Model (ITU-R BS.2076) and whose `chna` chunk ties
//! each channel to that description.
//!
//! Two kinds of content are written:
//! - a **bed**: a stereo mix for the loudspeakers of layout 0+2+0, referring to the common
//!   definitions of BS.2094;
//! - **objects**: mono signals with a fixed direction each.
//!
//! This is what a stereo engine can say truthfully. It is not a Dolby Atmos master file: there
//! is no 7.1.2 bed, no height, no moving objects, no binaural settings and no Dolby `dbmd` chunk.
mod xml;

use crate::dither::Dither;
use crate::part::write_then_rename;
use crate::pcm::{Encoder, Resolution, BLOCK};
use crate::wav;
use std::io::{self, BufReader, Read, Write};
use std::path::{Path, PathBuf};

/// The most channels of a file (a Dolby Atmos master has no more).
pub const MAX_CHANNELS: usize = 128;

/// Where the samples of one channel are.
#[derive(Clone, Debug)]
pub enum Samples {
    Memory(Vec<f32>),
    /// A file of 32-bit little-endian floats, one channel, so that a long song with many
    /// objects need not be held in memory.
    File(PathBuf),
}

/// One thing in the programme.
#[derive(Clone, Debug)]
pub enum Item {
    /// A stereo bed: left and right.
    Bed {
        name: String,
        left: Samples,
        right: Samples,
    },
    /// A mono object at `azimuth` degrees; positive is to the left, as BS.2076 counts.
    Object {
        name: String,
        azimuth: f32,
        samples: Samples,
    },
}

impl Item {
    fn channels(&self) -> usize {
        match self {
            Self::Bed { .. } => 2,
            Self::Object { .. } => 1,
        }
    }

    fn samples(&self) -> Vec<&Samples> {
        match self {
            Self::Bed { left, right, .. } => vec![left, right],
            Self::Object { samples, .. } => vec![samples],
        }
    }
}

/// An ADM file to write. Every channel is `frames` long: shorter ones are filled with silence.
#[derive(Clone, Debug)]
pub struct Programme {
    pub title: String,
    pub sample_rate: u32,
    pub frames: u64,
    pub items: Vec<Item>,
}

/// A channel being read, block by block.
enum Reader<'a> {
    Memory(&'a [f32]),
    File(BufReader<std::fs::File>),
}

impl<'a> Reader<'a> {
    fn open(samples: &'a Samples) -> io::Result<Self> {
        Ok(match samples {
            Samples::Memory(s) => Self::Memory(s),
            Samples::File(path) => Self::File(BufReader::new(std::fs::File::open(path)?)),
        })
    }

    /// Fills `out` with the next samples, silence once the source ends.
    fn read(&mut self, out: &mut [f32]) -> io::Result<()> {
        match self {
            Self::Memory(left) => {
                let n = left.len().min(out.len());
                out[..n].copy_from_slice(&left[..n]);
                out[n..].fill(0.0);
                *left = &left[n..];
            }
            Self::File(file) => {
                for value in out {
                    let mut bytes = [0; 4];
                    *value = match file.read_exact(&mut bytes) {
                        Ok(()) => f32::from_le_bytes(bytes),
                        Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => 0.0,
                        Err(e) => return Err(e),
                    };
                }
            }
        }
        Ok(())
    }
}

/// Writes `programme` to `path` at 16 or 24 bits.
pub fn write(
    path: &Path,
    programme: &Programme,
    resolution: Resolution,
    dither: Dither,
) -> io::Result<()> {
    let channels: usize = programme.items.iter().map(Item::channels).sum();
    if channels == 0 || channels > MAX_CHANNELS {
        return Err(io::Error::other("an ADM file has 1 to 128 channels"));
    }
    if !matches!(programme.sample_rate, 48_000 | 96_000) || resolution == Resolution::Float32 {
        return Err(io::Error::other(
            "an ADM file is written at 48 or 96 kHz, in 16 or 24 bits",
        ));
    }
    let layout = wav::Layout {
        channels: channels as u16,
        sample_rate: programme.sample_rate,
        resolution,
        frames: programme.frames,
    };
    let (axml, chna) = xml::metadata(programme);
    let mut readers = programme
        .items
        .iter()
        .flat_map(Item::samples)
        .map(Reader::open)
        .collect::<io::Result<Vec<_>>>()?;
    write_then_rename(path, |out| {
        wav::header(
            out,
            &layout,
            &[(b"chna", chna), (b"axml", axml.into_bytes())],
        )?;
        let mut encoder = Encoder::new(
            layout.channels,
            layout.sample_rate,
            0,
            resolution,
            dither,
            false,
        );
        let mut interleaved = vec![0.0; BLOCK * channels];
        let mut one = vec![0.0; BLOCK];
        let mut bytes = Vec::new();
        let mut left = programme.frames;
        while left > 0 {
            let frames = left.min(BLOCK as u64) as usize;
            for (c, reader) in readers.iter_mut().enumerate() {
                reader.read(&mut one[..frames])?;
                for (frame, value) in one[..frames].iter().enumerate() {
                    interleaved[frame * channels + c] = *value;
                }
            }
            bytes.clear();
            encoder.encode(&interleaved[..frames * channels], &mut bytes);
            out.write_all(&bytes)?;
            left -= frames as u64;
        }
        if layout.data_len() % 2 == 1 {
            out.write_all(&[0])?;
        }
        Ok(())
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn chunk<'a>(bytes: &'a [u8], id: &[u8; 4]) -> &'a [u8] {
        let mut at = 12;
        while at + 8 <= bytes.len() {
            let len = u32::from_le_bytes(bytes[at + 4..at + 8].try_into().unwrap()) as usize;
            if &bytes[at..at + 4] == id {
                return &bytes[at + 8..at + 8 + len];
            }
            at += 8 + len + (len & 1);
        }
        panic!("no {id:?} chunk");
    }

    #[test]
    fn channels_are_interleaved_and_described() {
        let dir = tempfile::tempdir().unwrap();
        let raw = dir.path().join("object.raw");
        std::fs::write(&raw, 0.25f32.to_le_bytes().repeat(2)).unwrap();
        let programme = Programme {
            title: "A <mix> & more".into(),
            sample_rate: 48_000,
            frames: 3,
            items: vec![
                Item::Bed {
                    name: "Bed".into(),
                    left: Samples::Memory(vec![0.5; 3]),
                    right: Samples::Memory(vec![-0.5; 3]),
                },
                Item::Object {
                    name: "Voice".into(),
                    azimuth: 30.0,
                    samples: Samples::File(raw),
                },
            ],
        };
        let path = dir.path().join("a.wav");
        write(&path, &programme, Resolution::Int16, Dither::None).unwrap();
        let bytes = std::fs::read(&path).unwrap();
        let data: Vec<i16> = chunk(&bytes, b"data")
            .chunks(2)
            .map(|b| i16::from_le_bytes([b[0], b[1]]))
            .collect();
        // The third frame of the object is past its end.
        assert_eq!(
            data,
            [16384, -16384, 8192, 16384, -16384, 8192, 16384, -16384, 0]
        );
        let chna = chunk(&bytes, b"chna");
        assert_eq!(&chna[..4], &[3, 0, 3, 0]);
        assert_eq!(chna.len(), 4 + 3 * 40);
        assert_eq!(&chna[4..6], &[1, 0]);
        assert_eq!(&chna[6..18], b"ATU_00000001");
        assert_eq!(&chna[18..32], b"AT_00010001_01");
        assert_eq!(&chna[32..43], b"AP_00010002");
        assert_eq!(&chna[86 + 12..86 + 26], b"AT_00031001_01");
        let axml = std::str::from_utf8(chunk(&bytes, b"axml")).unwrap();
        assert!(axml.contains("A &lt;mix&gt; &amp; more"));
        assert!(axml.contains("<position coordinate=\"azimuth\">30.0000</position>"));
    }

    #[test]
    fn a_rate_an_atmos_tool_would_refuse_is_not_written() {
        let programme = Programme {
            title: String::new(),
            sample_rate: 44_100,
            frames: 0,
            items: vec![Item::Object {
                name: "a".into(),
                azimuth: 0.0,
                samples: Samples::Memory(Vec::new()),
            }],
        };
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.wav");
        assert!(write(&path, &programme, Resolution::Int24, Dither::None).is_err());
        assert!(!path.exists());
    }
}
