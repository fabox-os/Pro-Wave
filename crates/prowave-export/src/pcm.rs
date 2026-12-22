//! Interleaved audio and its PCM bytes, common to the containers.
use crate::dither::{Dither, Quantizer};

/// The sample format of a file.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Resolution {
    Int16,
    #[default]
    Int24,
    /// 32-bit floating point: the mix as it is rendered.
    Float32,
}

impl Resolution {
    pub fn bits(self) -> u32 {
        match self {
            Self::Int16 => 16,
            Self::Int24 => 24,
            Self::Float32 => 32,
        }
    }

    pub fn bytes(self) -> usize {
        self.bits() as usize / 8
    }
}

/// The file formats written here.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Container {
    #[default]
    Wave,
    Aiff,
    Caf,
}

impl Container {
    pub fn extension(self) -> &'static str {
        match self {
            Self::Wave => "wav",
            Self::Aiff => "aif",
            Self::Caf => "caf",
        }
    }
}

/// Audio to write: interleaved frames of `channels` samples each.
#[derive(Clone, Copy, Debug)]
pub struct Audio<'a> {
    pub samples: &'a [f32],
    pub channels: u16,
    pub sample_rate: u32,
    /// Which channel of the signal the first one here is (1 for the right file of a split
    /// pair), so that the channels of one signal never get the same dither noise.
    pub first_channel: u16,
}

impl<'a> Audio<'a> {
    /// Stereo audio.
    pub fn stereo(samples: &'a [f32], sample_rate: u32) -> Self {
        Self {
            samples,
            channels: 2,
            sample_rate,
            first_channel: 0,
        }
    }

    pub fn frames(&self) -> u64 {
        self.samples.len() as u64 / u64::from(self.channels.max(1))
    }

    /// Fails for audio no container here can hold.
    pub(crate) fn check(&self) -> std::io::Result<()> {
        if self.channels == 0 || self.sample_rate == 0 || self.sample_rate > 768_000 {
            return Err(std::io::Error::other("no channels or a bad sample rate"));
        }
        Ok(())
    }

    /// The length of the sample data at `resolution`, whole frames only.
    pub fn data_len(&self, resolution: Resolution) -> u64 {
        self.frames() * u64::from(self.channels) * resolution.bytes() as u64
    }
}

/// Frames turned into bytes at a time.
const BLOCK: usize = 4096;

/// Writes the sample data of `audio` (whole frames) to `out`, dithering 16 and 24 bits.
pub fn write_data(
    out: &mut impl std::io::Write,
    audio: &Audio,
    resolution: Resolution,
    dither: Dither,
    big_endian: bool,
) -> std::io::Result<()> {
    let channels = usize::from(audio.channels.max(1));
    let mut quantizers: Vec<Quantizer> = (0..channels)
        .map(|c| {
            let channel = usize::from(audio.first_channel) + c;
            Quantizer::new(dither, resolution.bits(), audio.sample_rate, channel)
        })
        .collect();
    let whole = audio.frames() as usize * channels;
    let mut bytes = Vec::with_capacity(BLOCK * channels * resolution.bytes());
    for block in audio.samples[..whole].chunks(BLOCK * channels) {
        bytes.clear();
        for frame in block.chunks(channels) {
            for (sample, quantizer) in frame.iter().zip(&mut quantizers) {
                match resolution {
                    Resolution::Float32 => {
                        let v = if sample.is_finite() { *sample } else { 0.0 };
                        bytes.extend_from_slice(&if big_endian {
                            v.to_be_bytes()
                        } else {
                            v.to_le_bytes()
                        });
                    }
                    Resolution::Int16 | Resolution::Int24 => {
                        let v = quantizer.next(*sample);
                        let n = resolution.bytes();
                        if big_endian {
                            bytes.extend_from_slice(&v.to_be_bytes()[4 - n..]);
                        } else {
                            bytes.extend_from_slice(&v.to_le_bytes()[..n]);
                        }
                    }
                }
            }
        }
        out.write_all(&bytes)?;
    }
    Ok(())
}

/// One channel of interleaved audio.
pub fn channel(samples: &[f32], channels: usize, index: usize) -> Vec<f32> {
    samples
        .iter()
        .skip(index)
        .step_by(channels.max(1))
        .copied()
        .collect()
}
