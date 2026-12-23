//! Prelisten in the browsers (Logic: a click on a loop plays it at the project's tempo and in
//! its key, in time with the song when it plays). The sound is made on a thread and handed to
//! the engine, which plays it past the tracks.
use super::adapt;
use crate::apple_loops;
use crate::i18n::trf;
pub use crate::model::Project;
use crate::ViewState;
use prowave_engine::AudioFile;
use prowave_engine::Command;
use prowave_engine::Engine;
use prowave_engine::Preview;
use std::path::Path;
use std::path::PathBuf;
use std::sync::mpsc;
use std::sync::mpsc::Receiver;
use std::sync::mpsc::TryRecvError;
/// Where the preview's level slider starts.
const DEFAULT_GAIN: f32 = 0.8;

/// What a preview was made for: the file, the project's tempo (whole BPM) and key.
type Wanted = (PathBuf, u32, &'static str);

pub struct PreviewState {
    pub path: Option<PathBuf>,
    pub made_for: Option<Wanted>,
    pub job: Option<Receiver<Result<Preview, String>>>,
    /// Something was given to the engine and not taken back.
    pub sent: bool,
    /// The level of the preview, 0..=1.
    pub gain: f32,
    pub sent_gain: f32,
    /// Played by an editor, so it goes on with the browser closed.
    pub keep: bool,
}

impl Default for PreviewState {
    fn default() -> Self {
        Self {
            path: None,
            made_for: None,
            job: None,
            sent: false,
            gain: DEFAULT_GAIN,
            sent_gain: DEFAULT_GAIN,
            keep: false,
        }
    }
}

impl PreviewState {
    /// A click on the row of `path`: plays it, or stops it when it is the one playing.
    pub fn toggle(&mut self, path: &Path) {
        self.keep = false;
        if self.is_on(path) {
            self.stop();
        } else {
            self.path = Some(path.to_path_buf());
            self.made_for = None;
        }
    }

    /// [`PreviewState::toggle`] for an editor, which plays with the browser closed.
    pub fn toggle_from_editor(&mut self, path: &Path) {
        self.toggle(path);
        self.keep = self.path.is_some();
    }

    /// The file playing, if one is.
    #[cfg(any(test, feature = "test-support"))]
    pub fn playing(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    pub fn stop(&mut self) {
        self.path = None;
        self.made_for = None;
        self.job = None;
    }

    pub fn is_on(&self, path: &Path) -> bool {
        self.path.as_deref() == Some(path)
    }
}

/// The longest file that is prelistened, in seconds.
const MAX_SECONDS: f64 = 600.0;

/// The sound of `path` for a project at `bpm` in `key`: a loop with tags is matched to them and
/// repeats in time, any other file plays once as it is.
pub fn make(path: &Path, bpm: f32, key: &str, gain: f32) -> Result<Preview, String> {
    let file = AudioFile::open(path).map_err(|e| e.to_string())?;
    if file.duration_secs() > MAX_SECONDS {
        return Err("the file is too long to preview".into());
    }
    let tags = apple_loops::read_file(path);
    let input = file.read_stereo().map_err(|e| e.to_string())?;
    let plan = adapt::plan(tags.as_ref(), bpm, key);
    let pcm = if plan.changes() {
        adapt::apply(&input, file.sample_rate, plan)?
    } else {
        input
    };
    // A loop repeats when it came out its beat count long.
    let beats = tags.and_then(|t| t.tempo).and_then(|own| {
        let beats = f64::from(own) * file.duration_secs() / 60.0;
        let seconds = pcm.len() as f64 / 2.0 / f64::from(file.sample_rate);
        let wanted = beats * 60.0 / f64::from(bpm.max(1.0));
        ((seconds - wanted).abs() < wanted * 0.01).then_some(beats)
    });
    Ok(Preview::new(pcm, file.sample_rate, beats, gain))
}

/// Once per frame: makes the sound that is wanted and gives it to the engine.
pub fn drive(p: &Project, s: &mut ViewState, engine: Option<&mut Engine>) {
    if s.browser.open.is_none() && !s.browser.preview.keep {
        s.browser.preview.stop();
    }
    let preview = &mut s.browser.preview;
    let Some(engine) = engine else {
        preview.stop();
        return;
    };
    let Some(path) = preview.path.clone() else {
        if preview.sent && engine.send(Command::Preview(None)) {
            preview.sent = false;
        }
        return;
    };
    let bpm = p.tempo_at(p.position_beats).round().max(1.0);
    let wanted = (path.clone(), bpm as u32, p.key);
    if preview.made_for.as_ref() != Some(&wanted) && preview.job.is_none() {
        let (tx, job) = mpsc::channel();
        let (key, gain) = (p.key, preview.gain);
        let spawned = crate::host::Builder::new()
            .name("prowave-preview".into())
            .spawn(move || {
                let _ = tx.send(make(&path, bpm, key, gain));
            });
        match spawned {
            Ok(_) => (preview.job, preview.made_for) = (Some(job), Some(wanted)),
            Err(e) => tracing::warn!("cannot start a preview: {e}"),
        }
    }
    let Some(job) = &preview.job else {
        if preview.sent_gain != preview.gain
            && engine.send(Command::PreviewGain { gain: preview.gain })
        {
            preview.sent_gain = preview.gain;
        }
        return;
    };
    match job.try_recv() {
        Err(TryRecvError::Empty) => {}
        Ok(Ok(sound)) => {
            preview.job = None;
            if engine.send(Command::Preview(Some(Box::new(sound)))) {
                preview.sent = true;
                preview.sent_gain = f32::NAN;
            }
        }
        Ok(Err(e)) => {
            let name = preview.path.as_ref().map(|p| p.display().to_string());
            preview.stop();
            s.status = Some(trf(
                "cannot preview {}: {}",
                &[&name.unwrap_or_default(), &e],
            ));
        }
        Err(TryRecvError::Disconnected) => preview.stop(),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn wait(p: &Project, s: &mut ViewState, engine: &mut Engine) {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
        drive(p, s, Some(engine));
        while s.browser.preview.job.is_some() && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(5));
            drive(p, s, Some(engine));
        }
        assert!(
            s.browser.preview.job.is_none(),
            "the preview was not made in time"
        );
    }

    fn level(engine: &mut Engine, frames: usize) -> f32 {
        let mut out = vec![0.0f32; frames * 2];
        engine.render_offline(&mut out).unwrap();
        out.iter().fold(0.0f32, |m, s| m.max(s.abs()))
    }

    #[test]
    fn a_click_plays_the_loop_and_a_second_click_stops_it() {
        let dir = tempfile::tempdir().unwrap();
        super::super::factory::write_all(dir.path()).unwrap();
        let path = dir.path().join("Wave Bass 01.caf");
        let mut p = Project::demo();
        p.tempo = 80.0;
        let mut s = ViewState::new();
        s.browser.open = Some(crate::file_browser::Tab::Loops);
        let mut engine = Engine::pulled(48_000).unwrap();
        s.browser.preview.toggle(&path);
        wait(&p, &mut s, &mut engine);
        assert!(level(&mut engine, 48_000) > 0.05, "the loop is heard");
        // It repeats: two bars at 80 BPM are six seconds, and it goes on.
        for _ in 0..7 {
            level(&mut engine, 48_000);
        }
        assert!(level(&mut engine, 48_000) > 0.05);
        s.browser.preview.toggle(&path);
        drive(&p, &mut s, Some(&mut engine));
        level(&mut engine, 4_800);
        assert!(level(&mut engine, 4_800) < 1e-4, "stopped");
    }

    #[test]
    fn a_preview_is_made_at_the_project_tempo_and_key() {
        let dir = tempfile::tempdir().unwrap();
        super::super::factory::write_all(dir.path()).unwrap();
        // Two bars at 100 BPM (4.8 s) made for 80 BPM are 6 s long.
        let path = dir.path().join("Wave Bass 01.caf");
        let slow = make(&path, 80.0, "Amin", 1.0).unwrap();
        let fast = make(&path, 100.0, "Amin", 1.0).unwrap();
        assert!(make(&dir.path().join("missing.caf"), 80.0, "Amin", 1.0).is_err());
        let seconds = |preview: Preview| {
            let mut engine = Engine::pulled(48_000).unwrap();
            assert!(engine.send(Command::SetMasterGain { linear: 1.0 }));
            assert!(engine.send(Command::Preview(Some(Box::new(preview)))));
            let mut out = vec![0.0f32; 48_000 * 2 * 12];
            engine.render_offline(&mut out).unwrap();
            out
        };
        // The loop comes round again at the end of its own length.
        let (slow, fast) = (seconds(slow), seconds(fast));
        let again = |out: &[f32], secs: f64| {
            let at = (secs * 48_000.0) as usize;
            (1_000..5_000)
                .map(|i| (out[2 * i] - out[2 * (at + i)]).abs())
                .fold(0.0f32, f32::max)
        };
        assert!(again(&slow, 6.0) < 0.02, "{}", again(&slow, 6.0));
        assert!(again(&fast, 4.8) < 0.02, "{}", again(&fast, 4.8));
    }
}
