//! Final integer PCM export. TPDF dither is two independent uniform variates subtracted
//! in the integer sample's units, immediately before rounding and saturation. No audio
//! callback uses this module; file encoding is performed by the bounce writer.
use std::io::{BufWriter, Write};
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PcmDepth {
    Pcm16,
    Pcm24,
}
impl PcmDepth {
    pub const fn bits(self) -> u16 {
        match self {
            Self::Pcm16 => 16,
            Self::Pcm24 => 24,
        }
    }
}

/// A deterministic stream per stereo channel. Split mono exports use the same channel
/// stream as an interleaved export (and not the same stream for both sides).
pub(crate) struct Quantizer {
    state: [u64; 2],
    scale: f64,
    min: i32,
    max: i32,
    dither: bool,
}
impl Quantizer {
    pub(crate) fn new(depth: PcmDepth, dither: bool, flac_scale: bool) -> Self {
        let scale = 1i32 << (depth.bits() - 1);
        Self {
            state: [0x5ca2_9abf_54c9_2371, 0x8e74_f910_62da_eb5d],
            scale: f64::from(if flac_scale { scale - 1 } else { scale }),
            min: -scale,
            max: scale - 1,
            dither,
        }
    }

    fn uniform(state: &mut u64) -> f64 {
        // SplitMix64. The most significant 53 bits map exactly to a uniform [0,1).
        *state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = *state;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^= z >> 31;
        ((z >> 11) as f64) * (1.0 / 9_007_199_254_740_992.0)
    }

    pub(crate) fn sample(&mut self, value: f32, channel: usize) -> i32 {
        let x = if value.is_finite() {
            f64::from(value).clamp(-1.0, 1.0)
        } else {
            0.0
        };
        let noise = if self.dither {
            let state = &mut self.state[channel];
            Self::uniform(state) - Self::uniform(state)
        } else {
            0.0
        };
        (x * self.scale + noise)
            .round()
            .clamp(f64::from(self.min), f64::from(self.max)) as i32
    }
}

/// Writes mono or stereo little-endian integer PCM WAV. Select `None` for both
/// interleaved channels; `Some(0)` or `Some(1)` picks the corresponding original
/// channel. A temporary file beside the final path is renamed when fully written.
pub fn write_pcm_wav(
    path: &Path,
    stereo: &[f32],
    sample_rate: u32,
    depth: PcmDepth,
    dither: bool,
    channel: Option<usize>,
) -> std::io::Result<()> {
    if channel.is_some_and(|c| c > 1) || !stereo.len().is_multiple_of(2) || sample_rate == 0 {
        return Err(std::io::Error::other("invalid PCM WAV format"));
    }
    let channels = if channel.is_some() { 1u16 } else { 2u16 };
    let width = depth.bits() / 8;
    let block = channels * width;
    let rate = sample_rate
        .checked_mul(u32::from(block))
        .ok_or_else(|| std::io::Error::other("PCM WAV byte rate out of range"))?;
    let data = (stereo.len() / 2)
        .checked_mul(usize::from(block))
        .and_then(|bytes| u32::try_from(bytes).ok())
        .ok_or_else(|| std::io::Error::other("too long for a WAV file"))?;
    // RIFF chunks are word-aligned, but the data chunk header excludes the pad byte.
    let pad = data & 1;
    let riff = data
        .checked_add(36)
        .and_then(|n| n.checked_add(pad))
        .ok_or_else(|| std::io::Error::other("too long for a WAV file"))?;
    let tmp = path.with_extension("wav.part");
    let file = std::fs::File::create(&tmp)?;
    let mut w = BufWriter::new(file);
    w.write_all(b"RIFF")?;
    w.write_all(&riff.to_le_bytes())?;
    w.write_all(b"WAVEfmt ")?;
    w.write_all(&16u32.to_le_bytes())?;
    w.write_all(&1u16.to_le_bytes())?; // integer PCM
    w.write_all(&channels.to_le_bytes())?;
    w.write_all(&sample_rate.to_le_bytes())?;
    w.write_all(&rate.to_le_bytes())?;
    w.write_all(&block.to_le_bytes())?;
    w.write_all(&depth.bits().to_le_bytes())?;
    w.write_all(b"data")?;
    w.write_all(&data.to_le_bytes())?;
    let mut quantizer = Quantizer::new(depth, dither, false);
    for frame in stereo.as_chunks::<2>().0 {
        for (c, &sample) in frame.iter().enumerate() {
            if channel.is_none_or(|selected| selected == c) {
                let quantized = quantizer.sample(sample, c).to_le_bytes();
                w.write_all(&quantized[..usize::from(width)])?;
            }
        }
    }
    if pad != 0 {
        w.write_all(&[0])?;
    }
    w.flush()?;
    // Close before rename, also on Windows.
    drop(w);
    std::fs::rename(tmp, path)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    #[test]
    fn tpdf_is_deterministic_independent_and_keeps_sub_step_bias() {
        let mut a = Quantizer::new(PcmDepth::Pcm16, true, false);
        let mut b = Quantizer::new(PcmDepth::Pcm16, true, false);
        let step = 0.3 / 32768.0;
        let mut total = 0i64;
        let mut different = 0;
        for _ in 0..60_000 {
            let left = a.sample(step, 0);
            let right = a.sample(step, 1);
            assert_eq!(left, b.sample(step, 0));
            assert_eq!(right, b.sample(step, 1));
            assert!((-1..=1).contains(&left));
            total += i64::from(left);
            different += usize::from(left != right);
        }
        assert!((total as f64 / 60_000.0 - 0.3).abs() < 0.015);
        assert!(different > 20_000);
        let mut off = Quantizer::new(PcmDepth::Pcm16, false, false);
        assert_eq!(off.sample(step, 0), 0);
    }
    #[test]
    fn clips_in_range_and_contains_non_finite_samples() {
        for (depth, scale) in [(PcmDepth::Pcm16, 32768), (PcmDepth::Pcm24, 8388608)] {
            let mut off = Quantizer::new(depth, false, false);
            assert_eq!(off.sample(-2.0, 0), -scale);
            assert_eq!(off.sample(2.0, 1), scale - 1);
            assert_eq!(off.sample(0.5, 0), scale / 2);
            assert_eq!(off.sample(f32::NAN, 0), 0);
            assert_eq!(off.sample(f32::INFINITY, 1), 0);
            let mut on = Quantizer::new(depth, true, false);
            for _ in 0..100 {
                assert!((-scale..=scale - 1).contains(&on.sample(-3.0, 0)));
                assert!((-scale..=scale - 1).contains(&on.sample(3.0, 1)));
            }
        }
    }
    #[test]
    fn wav_headers_depth_channel_order_and_odd_mono_padding() {
        let dir = tempfile::tempdir().unwrap();
        let data = [-1.0, 1.0, 0.5, -0.5, 0.0, 0.0];
        let stereo = dir.path().join("stereo.wav");
        write_pcm_wav(&stereo, &data, 48000, PcmDepth::Pcm16, false, None).unwrap();
        let bytes = std::fs::read(&stereo).unwrap();
        assert_eq!(&bytes[20..24], &[1, 0, 2, 0]);
        assert_eq!(&bytes[34..36], &[16, 0]);
        assert_eq!(&bytes[40..44], &12u32.to_le_bytes());
        assert_eq!(&bytes[44..52], &[0, 128, 255, 127, 0, 64, 0, 192]);
        let mono = dir.path().join("mono.wav");
        write_pcm_wav(&mono, &data, 48000, PcmDepth::Pcm24, false, Some(0)).unwrap();
        let bytes = std::fs::read(&mono).unwrap();
        assert_eq!(&bytes[20..24], &[1, 0, 1, 0]);
        assert_eq!(&bytes[34..36], &[24, 0]);
        assert_eq!(&bytes[40..44], &9u32.to_le_bytes());
        assert_eq!(&bytes[4..8], &46u32.to_le_bytes());
        assert_eq!(&bytes[44..], &[0, 0, 128, 0, 0, 64, 0, 0, 0, 0]);
        let file = crate::AudioFile::open(&mono).unwrap();
        assert_eq!(file.frames, 3);
        assert_eq!(file.channels, 1);
    }
}
