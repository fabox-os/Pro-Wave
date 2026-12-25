//! AAF (Advanced Authoring Format) files with the audio inside: tracks of clips placed on a
//! timeline, which other audio and video programs open as a session.
//!
//! The layout follows the AAF Object Specification and Stored Format Specification: one
//! composition mob with a slot for each track and a timecode slot, a master mob and a source mob
//! for each clip, mono PCM essence. A track can state its volume and pan ([`Writer::set_mix`]);
//! there is no effect information. Only classes of the specification are used, and the meta
//! dictionary defines just the root one.
//!
//! Clips are written as they are added, so only one is held in memory at a time.
mod cfb;
mod mix;
mod model;
mod object;

use crate::dither::Dither;
use crate::pcm::{Encoder, Resolution};
use cfb::{Compound, ROOT};
pub use mix::{Level, Mix, MAX_POINTS};
use model::{Essence, Session, Stamp};
use std::fs::File;
use std::hash::{BuildHasher, Hasher};
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub const MAX_TRACKS: usize = 1024;
pub const MAX_CLIPS: usize = 16_384;
/// The longest name kept.
const NAME_CHARS: usize = 120;

/// Sixteen bytes that differ from one call to the next, shaped as a random UUID.
fn unique() -> [u8; 16] {
    let mut out = [0; 16];
    for half in out.chunks_mut(8) {
        // Each new `RandomState` has its own keys, from the system's random numbers.
        let mut hasher = std::collections::hash_map::RandomState::new().build_hasher();
        hasher.write_u8(0);
        half.copy_from_slice(&hasher.finish().to_le_bytes());
    }
    out[7] = out[7] & 0x0F | 0x40;
    out[8] = out[8] & 0x3F | 0x80;
    out
}

fn short(name: &str) -> String {
    name.chars().take(NAME_CHARS).collect()
}

/// An AAF file being written. Nothing is at the path until [`Writer::finish`].
pub struct Writer {
    file: Option<Compound<BufWriter<File>>>,
    path: PathBuf,
    part: PathBuf,
    session: Session,
    resolution: Resolution,
    /// Where the last clip of each track ends.
    ends: Vec<u64>,
}

impl Writer {
    /// Starts an AAF file called `name`, with 16 or 24-bit audio at `sample_rate`.
    pub fn create(
        path: &Path,
        name: &str,
        sample_rate: u32,
        resolution: Resolution,
    ) -> io::Result<Self> {
        if resolution == Resolution::Float32 || !(8_000..=384_000).contains(&sample_rate) {
            return Err(io::Error::other(
                "an AAF file takes 16 or 24-bit audio at 8 to 384 kHz",
            ));
        }
        let mut part = path.as_os_str().to_owned();
        part.push(".part");
        let part = PathBuf::from(part);
        let file = Compound::new(BufWriter::new(File::create(&part)?), model::ROOT_CLASS)?;
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        Ok(Self {
            file: Some(file),
            path: path.to_path_buf(),
            part,
            session: Session {
                name: short(name),
                sample_rate,
                bits: resolution.bits(),
                tracks: Vec::new(),
                mixes: Vec::new(),
                clips: Vec::new(),
                composition: model::mob_id(unique()),
                product: unique(),
                generation: unique(),
                stamp: Stamp::at(now),
            },
            resolution,
            ends: Vec::new(),
        })
    }

    /// A new track, at the bottom. Returns its number.
    pub fn add_track(&mut self, name: &str) -> io::Result<usize> {
        if self.session.tracks.len() >= MAX_TRACKS {
            return Err(io::Error::other("too many tracks for an AAF file"));
        }
        self.session.tracks.push(short(name));
        self.session.mixes.push(None);
        self.ends.push(0);
        Ok(self.ends.len() - 1)
    }

    /// The volume and pan of `track`. Values out of range are brought into it.
    pub fn set_mix(&mut self, track: usize, mix: Mix) -> io::Result<()> {
        let Some(slot) = self.session.mixes.get_mut(track) else {
            return Err(io::Error::other("there is no such track"));
        };
        *slot = Some(mix.checked());
        Ok(())
    }

    /// A mono clip on `track` from frame `start`. Clips of a track are added in order and do
    /// not overlap; an empty one is left out.
    pub fn add_clip(
        &mut self,
        track: usize,
        name: &str,
        start: u64,
        samples: &[f32],
    ) -> io::Result<()> {
        let Some(end) = self.ends.get_mut(track) else {
            return Err(io::Error::other("there is no such track"));
        };
        if samples.is_empty() {
            return Ok(());
        }
        if start < *end {
            return Err(io::Error::other("two clips of a track overlap"));
        }
        if self.session.clips.len() >= MAX_CLIPS {
            return Err(io::Error::other("too many clips for an AAF file"));
        }
        let Some(file) = self.file.as_mut() else {
            return Err(io::Error::other("the file is already written"));
        };
        let mut bytes = Vec::with_capacity(samples.len() * self.resolution.bytes());
        Encoder::new(
            1,
            self.session.sample_rate,
            track as u16,
            self.resolution,
            Dither::Tpdf,
            false,
        )
        .encode(samples, &mut bytes);
        let data = file.place(&bytes)?;
        let length = samples.len() as u64;
        *end = start + length;
        self.session.clips.push(Essence {
            name: short(name),
            master: model::mob_id(unique()),
            source: model::mob_id(unique()),
            data,
            length,
            start,
            track,
        });
        Ok(())
    }

    /// Writes the description of the clips and puts the file at its path.
    pub fn finish(mut self) -> io::Result<()> {
        if self.session.clips.is_empty() {
            return Err(io::Error::other("there is no audio to put in the AAF file"));
        }
        let Some(mut file) = self.file.take() else {
            return Err(io::Error::other("the file is already written"));
        };
        let root = model::root(&self.session);
        object::write(&mut file, ROOT, root)?;
        let table = file.place(&model::referenced_properties(&self.session))?;
        file.stream(ROOT, "referenced properties", table)?;
        let mut out = file.finish(model::FILE_CLASS)?;
        out.flush()?;
        drop(out);
        std::fs::rename(&self.part, &self.path)?;
        Ok(())
    }
}

impl Drop for Writer {
    fn drop(&mut self) {
        // Gone already when the file was finished.
        let _ = std::fs::remove_file(&self.part);
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn u32_at(bytes: &[u8], at: usize) -> u32 {
        u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
    }

    /// The chain of a stream from `start` in the file's FAT.
    fn chain(bytes: &[u8], start: u32) -> Vec<u32> {
        let fats: Vec<u32> = (0..u32_at(bytes, 0x2C))
            .map(|n| u32_at(bytes, 0x4C + 4 * n as usize))
            .collect();
        let mut out = Vec::new();
        let mut at = start;
        while at < 0xFFFF_FFFC {
            out.push(at);
            let sector = fats[(at / 1024) as usize] as usize;
            at = u32_at(bytes, (sector + 1) * 4096 + 4 * (at % 1024) as usize);
        }
        out
    }

    #[test]
    fn a_file_has_the_structure_of_a_compound_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.aaf");
        let mut writer = Writer::create(&path, "Song", 48_000, Resolution::Int24).unwrap();
        let track = writer.add_track("Voice").unwrap();
        writer.add_clip(track, "one", 0, &[0.5; 3000]).unwrap();
        writer.add_clip(track, "two", 4000, &[0.25; 10]).unwrap();
        assert!(writer.add_clip(track, "over", 4005, &[0.0; 4]).is_err());
        writer.finish().unwrap();
        let bytes = std::fs::read(&path).unwrap();
        assert_eq!(bytes.len() % 4096, 0);
        assert_eq!(&bytes[..4], &[0xD0, 0xCF, 0x11, 0xE0]);
        assert_eq!(&bytes[8..24], &model::FILE_CLASS);
        // The first clip's essence: 9000 bytes from sector 0, in three sectors.
        assert_eq!(chain(&bytes, 0), [0, 1, 2]);
        // Half of full scale, give or take the dither.
        let first = u32_at(&bytes, 4096) & 0xFF_FFFF;
        assert!(first.abs_diff(0x40_0000) <= 1, "{first:#x}");
        // The directory is as long as the header says.
        let directory = chain(&bytes, u32_at(&bytes, 0x30));
        assert_eq!(directory.len() as u32, u32_at(&bytes, 0x28));
        let root = (directory[0] as usize + 1) * 4096;
        assert_eq!(&bytes[root..root + 6], &[b'R', 0, b'o', 0, b'o', 0]);
        assert!(!dir.path().join("a.aaf.part").exists());
        // LibAAF refuses a file whose meta dictionary has no class definition.
        assert!(holds(&bytes, "InterchangeObject"));
        assert!(!holds(&bytes, "LinearInterp"));
    }

    fn holds(bytes: &[u8], text: &str) -> bool {
        let text: Vec<u8> = text.encode_utf16().flat_map(u16::to_le_bytes).collect();
        bytes.windows(text.len()).any(|w| w == text)
    }

    #[test]
    fn a_mixed_track_defines_the_operations_it_uses() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.aaf");
        let mut writer = Writer::create(&path, "Song", 48_000, Resolution::Int24).unwrap();
        let track = writer.add_track("Voice").unwrap();
        writer.add_clip(track, "one", 0, &[0.5; 100]).unwrap();
        let mix = |gain| Mix {
            gain,
            pan: Level::Fixed(0.5),
        };
        let ramp = Level::Moving(vec![(0, 1.0), (100, 0.0)]);
        assert!(writer.set_mix(track + 1, mix(Level::Fixed(1.0))).is_err());
        writer.set_mix(track, mix(ramp)).unwrap();
        writer.finish().unwrap();
        let bytes = std::fs::read(&path).unwrap();
        for name in ["MonoAudioGain", "MonoAudioPan", "LinearInterp"] {
            assert!(holds(&bytes, name), "{name}");
        }
    }

    #[test]
    fn a_file_with_no_clip_or_given_up_leaves_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.aaf");
        let writer = Writer::create(&path, "Song", 48_000, Resolution::Int16).unwrap();
        assert!(writer.finish().is_err());
        drop(Writer::create(&path, "Song", 48_000, Resolution::Int16).unwrap());
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
        assert!(Writer::create(&path, "Song", 48_000, Resolution::Float32).is_err());
    }
}
