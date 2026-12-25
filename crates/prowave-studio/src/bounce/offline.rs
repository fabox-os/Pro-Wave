//! An offline bounce. The project is copied when the bounce starts and the copy is played
//! through an engine with no sound card; the frames are then written to the file. On the
//! desktop both run on threads of their own. In a browser, which has none, the render runs a
//! slice in each frame and the file is made as bytes, to be downloaded. The project's own
//! transport and solos are never touched.
use super::frames_between;
use super::play_once;
use super::render::render;
use super::render::RenderJob;
use super::render::Step;
use super::solo_only;
use super::Finished;
use super::Settings;
pub use super::Target;
use crate::bounce_output::Output;
use crate::bounce_tail::cut_after;
use crate::i18n::tr;
pub use crate::model::Project;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::AtomicU64;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::thread;
use std::thread::JoinHandle;
use std::time::Duration;
use std::time::Instant;

/// The most time of a frame a render without threads takes, so the interface keeps answering.
const SLICE: Duration = Duration::from_millis(30);

/// A bounce in progress on an engine with no sound card.
pub struct Offline {
    pub cancel: Arc<AtomicBool>,
    /// Frames rendered so far, for the progress; the bounce is `total` frames long.
    rendered: Arc<AtomicU64>,
    total: u64,
    target: Target,
    pub end_beat: f64,
    path: PathBuf,
    sample_rate: u32,
    output: Output,
    stage: Stage,
}

/// Where an offline bounce is: rendering its frames, writing them, or done.
enum Stage {
    Rendering(JoinHandle<Result<Option<Vec<f32>>, String>>),
    /// Rendering between frames, without a thread.
    Slices(Box<RenderJob>),
    Writing(JoinHandle<std::io::Result<()>>),
    Done(Result<Option<Finished>, String>),
}

const TRACK_CHANGED: &str =
    "the track changed during the bounce, so no file was written; bounce again";

impl Offline {
    pub fn begin(
        sample_rate: u32,
        project: &Project,
        span: (f64, f64),
        path: PathBuf,
        target: Target,
        solo: Option<usize>,
        settings: Settings,
    ) -> Result<Self, String> {
        let (start_beat, end_beat) = span;
        let mut copy = project.clone();
        play_once(&mut copy, start_beat);
        if settings.tail {
            cut_after(&mut copy, end_beat);
        }
        if let Some(track) = solo {
            solo_only(&mut copy.tracks, track);
        }
        let total = frames_between(&copy, start_beat, end_beat, sample_rate);
        let cancel = Arc::new(AtomicBool::new(false));
        let rendered = Arc::new(AtomicU64::new(0));
        let stage = if settings.in_frames {
            Stage::Slices(Box::new(RenderJob::new(
                copy,
                sample_rate,
                total,
                settings.tail,
            )?))
        } else {
            let cancel = Arc::clone(&cancel);
            let rendered = Arc::clone(&rendered);
            let tail = settings.tail;
            let thread = thread::Builder::new()
                .name("prowave-offline-bounce".into())
                .spawn(move || render(copy, sample_rate, total, tail, &rendered, &cancel))
                .map_err(|e| format!("cannot start the bounce: {e}"))?;
            Stage::Rendering(thread)
        };
        Ok(Self {
            cancel,
            rendered,
            total,
            target,
            end_beat,
            path,
            sample_rate,
            output: settings.output,
            stage,
        })
    }

    /// Moves the bounce on: renders a slice or starts the file write when the frames are
    /// ready, and checks the target at that moment. Returns whether it still runs.
    pub fn advance(&mut self, project: &Project) -> bool {
        let stage = std::mem::replace(&mut self.stage, Stage::Done(Ok(None)));
        self.stage = match stage {
            Stage::Rendering(thread) if !thread.is_finished() => Stage::Rendering(thread),
            Stage::Rendering(thread) => match thread.join() {
                Ok(Ok(Some(samples))) => self.write(project, samples),
                Ok(Ok(None)) => Stage::Done(Ok(None)),
                Ok(Err(e)) => Stage::Done(Err(e)),
                Err(_) => Stage::Done(Err("the bounce stopped unexpectedly".to_string())),
            },
            Stage::Slices(job) => self.slice(project, job),
            Stage::Writing(thread) if !thread.is_finished() => Stage::Writing(thread),
            Stage::Writing(thread) => Stage::Done(match thread.join() {
                Ok(Ok(())) => Ok(Some(Finished::file(
                    // Of a split pair, the left file.
                    self.output.paths(&self.path).swap_remove(0),
                ))),
                Ok(Err(e)) => Err(format!("{}: {e}", self.path.display())),
                Err(_) => Err("the bounce stopped unexpectedly".to_string()),
            }),
            done @ Stage::Done(_) => done,
        };
        !matches!(self.stage, Stage::Done(_))
    }

    /// Renders for up to [`SLICE`] of this frame.
    fn slice(&mut self, project: &Project, mut job: Box<RenderJob>) -> Stage {
        let until = Instant::now() + SLICE;
        loop {
            if self.cancel.load(Ordering::Acquire) {
                return Stage::Done(Ok(None));
            }
            match job.step() {
                Ok(Step::Rendered) => {
                    self.rendered.store(job.frames_done(), Ordering::Relaxed);
                    if Instant::now() >= until {
                        return Stage::Slices(job);
                    }
                }
                Ok(Step::Waiting) => return Stage::Slices(job),
                Ok(Step::Finished(samples)) => return self.encode(project, samples),
                Err(e) => return Stage::Done(Err(e)),
            }
        }
    }

    /// Starts writing the file on a thread.
    fn write(&self, project: &Project, samples: Vec<f32>) -> Stage {
        if !self.target.still_there(project) {
            return Stage::Done(Err(TRACK_CHANGED.to_string()));
        }
        let path = self.path.clone();
        let rate = self.sample_rate;
        let output = self.output;
        match thread::Builder::new()
            .name("prowave-bounce-write".into())
            .spawn(move || output.write(&path, samples, rate))
        {
            Ok(writer) => Stage::Writing(writer),
            Err(e) => Stage::Done(Err(format!("cannot write the bounce: {e}"))),
        }
    }

    /// Makes the file's bytes at once, where there is no file system.
    fn encode(&self, project: &Project, samples: Vec<f32>) -> Stage {
        if !self.target.still_there(project) {
            return Stage::Done(Err(TRACK_CHANGED.to_string()));
        }
        Stage::Done(
            self.output
                .encode(&self.path, samples, self.sample_rate)
                .map(|files| {
                    let name = files.first().map(|(n, _)| n.clone()).unwrap_or_default();
                    Some(Finished {
                        path: PathBuf::from(name),
                        files,
                    })
                })
                .map_err(|e| format!("{}: {e}", self.path.display())),
        )
    }

    pub fn progress(&self) -> f32 {
        match &self.stage {
            Stage::Rendering(_) | Stage::Slices(_) if self.total > 0 => {
                (self.rendered.load(Ordering::Relaxed) as f64 / self.total as f64).clamp(0.0, 1.0)
                    as f32
            }
            Stage::Rendering(_) | Stage::Slices(_) => 0.0,
            Stage::Writing(_) | Stage::Done(_) => 1.0,
        }
    }

    pub fn finish(mut self) -> Result<Option<Finished>, String> {
        match std::mem::replace(&mut self.stage, Stage::Done(Ok(None))) {
            Stage::Done(result) => result,
            _ => Err(tr("the bounce has not finished").to_string()),
        }
    }
}

impl Drop for Offline {
    /// A bounce dropped while it renders stops at its next block; its thread is not waited for.
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Release);
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::bounce::Bounce;
    use crate::bounce_output::FileKind;
    use crate::export_tracks::test_support::two_tracks;
    use prowave_export::{Dither, Normalize, Resolution};
    use std::path::Path;

    /// Runs a bounce of one bar of the two tracks as the app does, a frame at a time.
    fn bounce(path: &Path, output: Output, in_frames: bool, frames: &mut usize) -> Finished {
        let mut p = two_tracks();
        let settings = Settings {
            output,
            tail: true,
            rate: Some(44_100),
            realtime: false,
            in_frames,
        };
        let mut running =
            Bounce::start_as(None, &mut p, None, 0.0, 4.0, path.to_path_buf(), settings).unwrap();
        let mut last = 0.0;
        while running.advance(&p) {
            let now = running.progress(&p);
            assert!(now >= last, "progress goes forward: {last} then {now}");
            last = now;
            *frames += 1;
            thread::sleep(Duration::from_millis(1));
        }
        running.finish(None, &mut p, true).unwrap().unwrap()
    }

    fn output(kind: FileKind, split: bool) -> Output {
        Output {
            kind,
            resolution: Resolution::Int24,
            dither: Dither::None,
            normalize: Normalize::OverloadProtection,
            split,
            bit_rate: 256,
            lossless: false,
        }
    }

    fn samples(bytes: &[u8], name: &str) -> Vec<f32> {
        let held = PathBuf::from("/web/test-bounce").join(name);
        prowave_engine::memfs::insert(held.clone(), bytes.to_vec());
        let file = prowave_engine::AudioFile::open(&held).unwrap();
        assert_eq!(file.sample_rate, 44_100, "{name}");
        let samples = file.read_stereo().unwrap();
        prowave_engine::memfs::remove(&held);
        samples
    }

    #[test]
    fn a_bounce_without_threads_gives_the_bytes_the_desktop_writes() {
        let dir = tempfile::tempdir().unwrap();
        for (name, kind) in [
            ("a.wav", FileKind::Wave),
            ("b.aif", FileKind::Aiff),
            ("c.caf", FileKind::Caf),
            ("d.flac", FileKind::Flac),
        ] {
            let path = dir.path().join(name);
            let mut frames = 0;
            let done = bounce(&path, output(kind, false), false, &mut frames);
            assert!(done.files.is_empty());
            let written = std::fs::read(&done.path).unwrap();
            let in_memory = bounce(Path::new(name), output(kind, false), true, &mut frames);
            assert!(!path.with_file_name("x").exists());
            assert_eq!(in_memory.path, PathBuf::from(name));
            assert_eq!(in_memory.files.len(), 1);
            assert_eq!(in_memory.files[0].0, name);
            let (a, b) = (
                samples(&written, name),
                samples(&in_memory.files[0].1, name),
            );
            assert!(a.iter().any(|s| s.abs() > 0.05), "{name} is not silent");
            assert_eq!(a, b, "{name}");
        }
    }

    #[test]
    fn a_split_bounce_without_threads_downloads_both_sides() {
        let done = bounce(
            Path::new("Song.wav"),
            output(FileKind::Wave, true),
            true,
            &mut 0,
        );
        let names: Vec<_> = done.files.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(names, ["Song.L.wav", "Song.R.wav"]);
        assert_eq!(done.path, PathBuf::from("Song.L.wav"));
    }

    #[test]
    fn a_bounce_without_threads_can_be_cancelled() {
        let mut p = two_tracks();
        let mut settings = Settings::plain(Path::new("a.wav"));
        settings.in_frames = true;
        let mut running =
            Bounce::start_as(None, &mut p, None, 0.0, 4000.0, "a.wav".into(), settings).unwrap();
        assert!(running.advance(&p), "a long song takes more than a frame");
        running.cancel(&mut p);
        assert!(!running.advance(&p));
        assert!(running.finish(None, &mut p, true).unwrap().is_none());
    }
}
