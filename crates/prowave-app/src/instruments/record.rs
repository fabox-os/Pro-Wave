//! Recording a sound into Quick Sampler from the audio input chosen for the program.

use std::path::PathBuf;

use prowave_engine::{Capture, InputSource};

use crate::i18n::trf;

/// A recording in progress.
pub struct Recording {
    capture: Capture,
    id: u32,
    started: std::time::Instant,
    level: f32,
    peaks: Vec<f32>,
}

/// The first free `Quick Sampler N.wav` in the recordings folder.
fn new_file() -> Result<PathBuf, String> {
    let dir = crate::project_io::recordings_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    (1..10_000)
        .map(|n| dir.join(format!("Quick Sampler {n}.wav")))
        .find(|p| !p.exists())
        .ok_or_else(|| dir.display().to_string())
}

impl Recording {
    /// Starts recording the input `device` (`None`: the system's default).
    pub fn start(device: Option<&str>) -> Result<Self, String> {
        let fail = |e: String| trf("Cannot record: {}", &[&e]);
        let file = new_file().map_err(fail)?;
        let mut capture = Capture::open(device).map_err(|e| fail(e.to_string()))?;
        let source = if capture.channels() >= 2 {
            InputSource::Stereo(0)
        } else {
            InputSource::Mono(0)
        };
        let id = capture
            .start(&file, source, 0)
            .map_err(|e| fail(e.to_string()))?;
        Ok(Self {
            capture,
            id,
            started: std::time::Instant::now(),
            level: 0.0,
            peaks: Vec::new(),
        })
    }

    pub fn seconds(&self) -> f32 {
        self.started.elapsed().as_secs_f32()
    }

    /// The input level, falling back slowly.
    pub fn level(&mut self) -> f32 {
        self.capture.take_peaks(&mut self.peaks);
        let now = self.peaks.iter().fold(0.0f32, |m, p| m.max(*p));
        self.level = now.max(self.level * 0.85);
        self.level
    }

    /// Ends the recording and returns its file.
    pub fn stop(mut self) -> Result<PathBuf, String> {
        match self.capture.stop(self.id) {
            Ok(done) if done.frames > 0 => Ok(done.path),
            Ok(_) => Err(trf("Cannot record: {}", &[&"0 s"])),
            Err(e) => Err(trf("Cannot record: {}", &[&e.to_string()])),
        }
    }
}
