//! What the Sampler and Quick Sampler read out of a recording: its pitch and where its sound
//! starts and ends.

use std::path::Path;

/// How much of a recording is listened to for its pitch.
const PITCH_SECONDS: u32 = 10;
/// Frames quieter than this are silence (-60 dB).
const SILENCE: f32 = 0.001;

/// The key of the longest note heard in `frames`.
fn key_of_frames(frames: &[[f32; 2]], sample_rate: u32) -> Option<u8> {
    let most = sample_rate.saturating_mul(PITCH_SECONDS) as usize;
    let mono: Vec<f32> = frames
        .iter()
        .take(most)
        .map(|f| (f[0] + f[1]) * 0.5)
        .collect();
    let mut analyzer = prowave_engine::Analyzer::new(sample_rate);
    mono.iter().for_each(|&x| analyzer.push(x));
    let onsets = analyzer.finish().onsets;
    prowave_engine::detect_notes(&mono, sample_rate, &onsets)
        .into_iter()
        .max_by(|a, b| (a.end - a.start).total_cmp(&(b.end - b.start)))
        .map(|n| n.pitch.round().clamp(0.0, 127.0) as u8)
}

/// The first frame with sound and the frame after the last one.
fn sound_bounds(frames: &[[f32; 2]]) -> Option<(u32, u32)> {
    let loud = |f: &[f32; 2]| f[0].abs() > SILENCE || f[1].abs() > SILENCE;
    let first = frames.iter().position(loud)?;
    let last = frames.iter().rposition(loud)?;
    let frame = |i: usize| u32::try_from(i).unwrap_or(u32::MAX);
    Some((frame(first), frame(last + 1)))
}

/// The key the sound at `path` plays, or why it cannot be told.
pub fn root_key(path: &Path) -> Result<u8, String> {
    let sample = crate::sampler_load::load_sample(path, false)?;
    key_of_frames(&sample.frames, sample.sample_rate)
        .ok_or_else(|| crate::i18n::tr("no notes with a clear pitch found").into())
}

/// Where the sound of the file at `path` starts and ends, in frames; an end at the file's end
/// is 0, as in a zone.
pub fn bounds(path: &Path) -> Result<(u32, u32), String> {
    let sample = crate::sampler_load::load_sample(path, false)?;
    let (start, end) = sound_bounds(&sample.frames)
        .ok_or_else(|| crate::i18n::tr("The recording is silent").to_string())?;
    let end = if end as usize >= sample.frames.len() {
        0
    } else {
        end
    };
    Ok((start, end))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn a_tone_has_its_key_and_silence_around_it_is_found() {
        let rate = 48_000u32;
        let mut frames = vec![[0.0f32; 2]; 96_000];
        // A second of A4 from a quarter of a second in.
        for i in 0..48_000 {
            let v = 0.5 * (std::f32::consts::TAU * 440.0 * i as f32 / rate as f32).sin();
            frames[12_000 + i] = [v, v];
        }
        assert_eq!(key_of_frames(&frames, rate), Some(69));
        let (start, end) = sound_bounds(&frames).unwrap();
        assert!(start.abs_diff(12_000) < 10 && end.abs_diff(60_000) < 10);
        assert_eq!(sound_bounds(&[[0.0; 2]; 100]), None);
        assert_eq!(key_of_frames(&[[0.0; 2]; 4_800], rate), None);
    }
}
