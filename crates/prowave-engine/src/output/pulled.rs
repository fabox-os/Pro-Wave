//! An engine that its host pulls blocks from, on the host's one thread: the browser build runs
//! it inside an AudioWorklet, 128 frames at a time.
use super::{Engine, EngineError};
use crate::disk::DiskThread;

impl Engine {
    /// An engine for a host that pulls blocks itself in real time:
    /// [`Engine::render_offline`] makes each block. No thread is started; audio regions are
    /// read ahead between blocks, and one that is late plays silence, as on a sound card.
    pub fn pulled(sample_rate: u32) -> Result<Self, EngineError> {
        let mut engine = Self::offline_with(sample_rate, DiskThread::inline())?;
        if let Some(core) = engine.offline.as_mut() {
            core.set_offline(false);
        }
        Ok(engine)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::core::{Command, Song, TrackMix};
    use crate::AudioFile;
    use std::path::PathBuf;

    /// The block of an AudioWorklet, in frames.
    const BLOCK: usize = 128;

    fn render(engine: &mut Engine, blocks: usize) -> Vec<f32> {
        let mut out = Vec::new();
        let mut block = [0f32; BLOCK * 2];
        for _ in 0..blocks {
            engine.render_offline(&mut block).unwrap();
            out.extend_from_slice(&block);
        }
        out
    }

    fn peak_and_crossings(stereo: &[f32]) -> (f32, usize) {
        let left: Vec<f32> = stereo.iter().step_by(2).copied().collect();
        let peak = left.iter().fold(0f32, |m, s| m.max(s.abs()));
        let rising = left
            .windows(2)
            .filter(|w| w[0] < 0.0 && w[1] >= 0.0)
            .count();
        (peak, rising)
    }

    #[test]
    fn the_test_tone_comes_out_of_128_frame_blocks_at_its_frequency_and_level() {
        let mut engine = Engine::pulled(48_000).unwrap();
        assert!(engine.send(Command::SetTestTone {
            hz: 1000.0,
            gain: 0.5
        }));
        render(&mut engine, 8);
        // One second.
        let (peak, rising) = peak_and_crossings(&render(&mut engine, 375));
        assert!((rising as i64 - 1000).abs() <= 1, "{rising} Hz");
        // The master fader (0.8) applies.
        assert!((peak - 0.4).abs() < 0.01, "peak {peak}");
    }

    /// A WAV of a 440 Hz sine at amplitude 0.5, held in memory only.
    fn memory_wav(name: &str) -> PathBuf {
        let path =
            std::env::temp_dir().join(format!("prowave-memfs-{}-{name}", std::process::id()));
        let file = path.with_extension("wav");
        let samples: Vec<f32> = (0..48_000)
            .flat_map(|n| {
                let s = 0.5 * (std::f32::consts::TAU * 440.0 * n as f32 / 48_000.0).sin();
                [s, s]
            })
            .collect();
        crate::write_wav(&file, &samples, 48_000).unwrap();
        crate::memfs::insert(path.clone(), std::fs::read(&file).unwrap());
        std::fs::remove_file(file).unwrap();
        path
    }

    #[test]
    fn an_offline_render_without_a_disk_thread_hears_a_region_from_its_first_frame() {
        let path = memory_wav("offline");
        let file = AudioFile::open(&path).unwrap();
        let mut engine = Engine::offline_with(48_000, DiskThread::inline()).unwrap();
        // More clips than one service pass registers.
        let clips = (0..12).map(|_| engine.stream_clip(&file, 0, 0.0)).collect();
        assert!(engine.send(Command::SetSong(Box::new(
            Song::new(Vec::new(), vec![TrackMix::default()]).with_clips(clips)
        ))));
        assert!(engine.send(Command::Play));
        let out = render(&mut engine, 375);
        let (_, rising) = peak_and_crossings(&out);
        assert!((rising as i64 - 440).abs() <= 1, "{rising}");
        let (first, _) = peak_and_crossings(&out[..BLOCK * 2]);
        assert!(first > 0.2, "heard in the first block: {first}");
        crate::memfs::remove(&path);
    }

    #[test]
    fn a_region_held_in_memory_streams_without_a_disk_thread() {
        let path = memory_wav("region");
        let file = AudioFile::open(&path).unwrap();
        assert_eq!((file.sample_rate, file.frames), (48_000, 48_000));
        let mut engine = Engine::pulled(48_000).unwrap();
        let clip = engine.stream_clip(&file, 0, 0.0);
        assert!(engine.send(Command::SetSong(Box::new(
            Song::new(Vec::new(), vec![TrackMix::default()]).with_clips(vec![clip])
        ))));
        // Stopped: the read-ahead fills.
        render(&mut engine, 32);
        assert!(engine.send(Command::Play));
        render(&mut engine, 8);
        let (peak, rising) = peak_and_crossings(&render(&mut engine, 187));
        assert!(peak > 0.2, "the region is heard: peak {peak}");
        // 187 blocks are 0.4987 s: 219 periods of 440 Hz.
        assert!((rising as i64 - 219).abs() <= 2, "{rising}");
        crate::memfs::remove(&path);
        assert!(AudioFile::open(&path).is_err());
    }
}
