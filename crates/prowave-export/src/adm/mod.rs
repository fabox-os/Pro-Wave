//! Dolby Atmos master ADM BWF files: a WAVE (RF64 past 4 GB) file whose `axml` chunk describes
//! its channels with the Audio Definition Model and whose `chna` chunk ties each channel to
//! that description, written to the Dolby Atmos Master ADM Profile v1.1: 24-bit PCM at 48 or
//! 96 kHz, a 7.1.2 bed and up to 118 objects whose positions move.
//!
//! The `dbmd` chunk (EBU Tech 3285 Supplement 6) holds the one kind of segment its public
//! description covers that says something true of this file, Audio Info. Dolby's own metadata
//! segments for Atmos are not publicly described and are not written, so a tool that looks
//! for them may treat the file as a plain ADM BWF. No Dolby tool has read these files.
mod container;
mod dbmd;
mod xml;

use crate::dither::Dither;
use crate::part::write_then_rename;
use crate::pcm::{Encoder, Resolution, BLOCK};
use std::io::{self, Write};
use std::path::Path;

/// Channels of the bed: L R C LFE Lss Rss Lrs Rrs Lts Rts.
pub const BED_CHANNELS: usize = 10;
/// Objects beside the bed.
pub const MAX_OBJECTS: usize = 128 - BED_CHANNELS;

/// Where an object is from `frame` on: x (-1 left to 1 right), y (-1 back to 1 front) and z
/// (0 ear height to 1 ceiling).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Move {
    pub frame: u64,
    pub position: [f32; 3],
}

/// A mono object and its way through the room.
#[derive(Clone, Debug)]
pub struct Object {
    pub name: String,
    /// 0 (a point) to 1 (all the room).
    pub size: f32,
    /// In the order of their frames. A moving object has one every 10 to 20 ms; the same
    /// position again, and a move sooner than 10 ms after the last, are left out of the file.
    pub moves: Vec<Move>,
}

/// A master to write: `frames` long, its channels the ten of the bed and then one for each
/// object.
#[derive(Clone, Debug)]
pub struct Programme {
    pub sample_rate: u32,
    pub frames: u64,
    pub objects: Vec<Object>,
    /// When the file is made, in seconds since 1970.
    pub created: u64,
}

/// What was found while writing.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Report {
    /// The largest sample, 1.0 being full scale.
    pub peak: f32,
    /// Samples beyond full scale, cut to it.
    pub clipped: u64,
}

impl Programme {
    /// Channels of the file.
    pub fn channels(&self) -> usize {
        BED_CHANNELS + self.objects.len()
    }
}

/// Writes `programme` to `path`. `audio` is asked for the samples in order: each call fills
/// whole frames of [`Programme::channels`] interleaved values.
pub fn write(
    path: &Path,
    programme: &Programme,
    audio: &mut dyn FnMut(&mut [f32]) -> io::Result<()>,
    dither: Dither,
) -> io::Result<Report> {
    if programme.objects.len() > MAX_OBJECTS {
        return Err(io::Error::other("a master holds 118 objects at most"));
    }
    if !matches!(programme.sample_rate, 48_000 | 96_000) || programme.frames == 0 {
        return Err(io::Error::other(
            "a master is written at 48 or 96 kHz and is not empty",
        ));
    }
    let channels = programme.channels();
    let (axml, chna) = xml::metadata(programme);
    let layout = container::Layout {
        channels: channels as u16,
        sample_rate: programme.sample_rate,
        frames: programme.frames,
    };
    let mut report = Report::default();
    write_then_rename(path, |out| {
        layout.header(out, &chna, axml.as_bytes(), dbmd::LEN)?;
        let mut encoder = Encoder::new(
            layout.channels,
            layout.sample_rate,
            0,
            Resolution::Int24,
            dither,
            false,
        );
        let mut interleaved = vec![0.0; BLOCK * channels];
        let mut bytes = Vec::new();
        let mut left = programme.frames;
        while left > 0 {
            let frames = left.min(BLOCK as u64) as usize;
            let block = &mut interleaved[..frames * channels];
            audio(block)?;
            for value in block.iter_mut() {
                if !value.is_finite() {
                    *value = 0.0;
                }
                report.peak = report.peak.max(value.abs());
                report.clipped += u64::from(value.abs() > 1.0);
                *value = value.clamp(-1.0, 1.0);
            }
            bytes.clear();
            encoder.encode(block, &mut bytes);
            out.write_all(&bytes)?;
            left -= frames as u64;
        }
        if layout.data_len() % 2 == 1 {
            out.write_all(&[0])?;
        }
        dbmd::write(out, report.peak.min(1.0), programme.created)
    })?;
    Ok(report)
}

#[cfg(test)]
mod profile_tests;
#[cfg(test)]
mod tests;
