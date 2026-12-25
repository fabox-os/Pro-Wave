//! Recording a sound into Quick Sampler from the audio input chosen for the program.
use crate::i18n::trf;
use prowave_engine::Capture;
use prowave_engine::CaptureError;
use prowave_engine::InputSource;
use std::path::PathBuf;

/// Opens the input a recording reads. Recording uses the audio device; a test gives a
/// synthetic one.
pub type OpenInput = dyn FnMut(Option<&str>) -> Result<Capture, CaptureError>;

/// A recording in progress.
pub struct Recording {
    capture: Capture,
    id: u32,
    started: std::time::Instant,
    level: f32,
    peaks: Vec<f32>,
}

/// A new `Quick Sampler N.wav`, in a folder of its own among the session's assets: saving the
/// project takes such a file into the project (a recording left elsewhere is removed when the
/// program closes, and the sound with it).
fn new_file() -> Result<PathBuf, String> {
    let assets = crate::project_io::session_media_dir().join(crate::project_assets::ASSET_DIR);
    std::fs::create_dir_all(&assets).map_err(|e| e.to_string())?;
    for n in 1..10_000 {
        let name = format!("Quick Sampler {n}");
        let folder = assets.join(&name);
        // Creating the folder takes the number, also against another recording starting now.
        match std::fs::create_dir(&folder) {
            Ok(()) => return Ok(folder.join(format!("{name}.wav"))),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e.to_string()),
        }
    }
    Err(assets.display().to_string())
}

impl Recording {
    /// Starts recording the input `device` (`None`: the system's default), opened with `open`.
    pub fn start(device: Option<&str>, open: Option<&mut OpenInput>) -> Result<Self, String> {
        let fail = |e: String| trf("Cannot record: {}", &[&e]);
        let file = new_file().map_err(fail)?;
        let mut capture = match open {
            Some(open) => open(device),
            None => Capture::open(device),
        }
        .map_err(|e| fail(e.to_string()))?;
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
