//! The real-time bounce: the song plays through the sound card and what the engine hands over
//! is gathered and written.
use super::{restore_solos, solo_only, Finished, Output, Target};
use crate::model::Project;
use prowave_engine::{CaptureSink, Command, Engine};
use rtrb::{Consumer, RingBuffer};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Duration;

/// The engine's ring holds about 1.4 s at 48 kHz. A collector thread empties it every couple
/// of milliseconds, so the ring only fills if that thread is starved for that long; if it
/// does, the engine counts the frames it lost and the bounce is refused.
const RING_FRAMES: usize = 65_536;
/// How long the collector sleeps when the ring is empty.
const COLLECT_EVERY: Duration = Duration::from_millis(2);

/// The real-time bounce: the song plays through the sound card, and the engine hands over what
/// is heard (`Command::SetCapture`).
pub struct RealTime {
    /// Gathers the engine's frames; returns them when stopped.
    pub(super) collector: Option<JoinHandle<Vec<f32>>>,
    pub(super) stop: Arc<AtomicBool>,
    /// Frames the engine's ring had no room for, shared with the engine.
    pub(super) dropped: Arc<AtomicU64>,
    pub(super) target: Target,
    pub(super) start_beat: f64,
    pub(super) end_beat: f64,
    /// The playhead's place, the cycle, the metronome and the solos before the bounce, put
    /// back when it ends.
    pub(super) was_at: f64,
    pub(super) was_cycle: bool,
    pub(super) was_metronome: bool,
    /// Each track's name and solo state before a track bounce (empty for a project bounce).
    pub(super) was_solos: Vec<(String, bool)>,
    pub(super) path: PathBuf,
    pub(super) sample_rate: u32,
    pub(super) output: Output,
}

impl RealTime {
    pub(super) fn begin(
        engine: &mut Engine,
        project: &mut Project,
        start_beat: f64,
        end_beat: f64,
        path: PathBuf,
        target: Target,
        solo: Option<usize>,
    ) -> Result<Self, String> {
        let (frames, received) = RingBuffer::<[f32; 2]>::new(RING_FRAMES);
        let stop = Arc::new(AtomicBool::new(false));
        let dropped = Arc::new(AtomicU64::new(0));
        let collector = {
            let stop = stop.clone();
            thread::Builder::new()
                .name("prowave-bounce".into())
                .spawn(move || collect(received, &stop))
                .map_err(|e| format!("cannot start the bounce: {e}"))?
        };
        let sink = CaptureSink {
            frames,
            dropped: dropped.clone(),
        };
        if !engine.send(Command::SetCapture(Some(sink))) {
            stop.store(true, Ordering::Release);
            let _ = collector.join();
            return Err("the engine is busy; try the bounce again".to_string());
        }
        let was_solos = match solo {
            Some(track) => solo_only(&mut project.tracks, track),
            None => Vec::new(),
        };
        let bounce = Self {
            collector: Some(collector),
            stop,
            dropped,
            target,
            start_beat,
            end_beat,
            was_at: project.position_beats,
            was_cycle: project.cycle,
            was_metronome: project.metronome,
            was_solos,
            output: Output::for_path(&path),
            path,
            sample_rate: engine.sample_rate(),
        };
        // A bounce plays once through, from its start, without the metronome's clicks (they
        // are mixed before the master fader, so they would be in the file).
        bounce.take_transport(project);
        Ok(bounce)
    }

    /// Takes the transport for the bounce: no cycle, no metronome, playing from the start.
    pub(super) fn take_transport(&self, project: &mut Project) {
        project.cycle = false;
        project.metronome = false;
        project.position_beats = self.start_beat;
        project.playing = true;
    }

    /// Puts the transport back the way it was before the bounce.
    pub(super) fn restore_transport(&self, project: &mut Project) {
        project.playing = false;
        project.cycle = self.was_cycle;
        project.metronome = self.was_metronome;
        project.position_beats = self.was_at;
        restore_solos(&mut project.tracks, &self.was_solos);
    }

    /// Whether the bounce is still running: the transport plays and has not reached the end.
    pub(super) fn poll(&self, project: &Project) -> bool {
        project.playing && project.position_beats < self.end_beat
    }

    /// The share of the section that has been played, 0 to 1.
    pub(super) fn progress(&self, project: &Project) -> f32 {
        let span = self.end_beat - self.start_beat;
        if span <= 0.0 {
            return 1.0;
        }
        (((project.position_beats - self.start_beat) / span) as f32).clamp(0.0, 1.0)
    }

    /// Stops the bounce and puts the transport back. With `reached_end`, the frames gathered
    /// are written to the file; without it (the user stopped) nothing is written.
    ///
    /// Errors (no file is written): the engine did not take the stop command, the capture ring
    /// lost frames, or the track being bounced changed while it ran.
    pub(super) fn finish(
        mut self,
        engine: &mut Engine,
        project: &mut Project,
        reached_end: bool,
    ) -> Result<Option<Finished>, String> {
        let stopped = engine.send(Command::SetCapture(None));
        self.restore_transport(project);
        self.stop.store(true, Ordering::Release);
        let samples = match self.collector.take().map(JoinHandle::join) {
            Some(Ok(samples)) => samples,
            Some(Err(_)) => return Err("the bounce stopped unexpectedly".to_string()),
            None => Vec::new(),
        };
        if !reached_end {
            return Ok(None);
        }
        if !stopped {
            return Err("the engine did not stop the bounce; no file was written".to_string());
        }
        let lost = self.dropped.load(Ordering::Relaxed);
        if lost > 0 {
            return Err(format!(
                "the bounce lost {lost} frames while the app was busy, so no file was written; bounce again"
            ));
        }
        let placeable = self.target.still_there(project);
        if matches!(self.target, Target::Track { .. }) && !placeable {
            return Err(
                "the track changed during the bounce, so no file was written; bounce again"
                    .to_string(),
            );
        }
        self.output
            .write(&self.path, samples, self.sample_rate)
            .map_err(|e| format!("{}: {e}", self.path.display()))?;
        Ok(Some(Finished {
            path: self.output.paths(&self.path).swap_remove(0),
            placeable,
        }))
    }
}

impl Drop for RealTime {
    /// A bounce that is dropped without `finish` still stops its collector thread.
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(handle) = self.collector.take() {
            let _ = handle.join();
        }
    }
}

/// Gathers the frames the engine writes until `stop` is set (every frame written before the
/// stop is read: the stop flag is read before each drain).
pub(super) fn collect(mut received: Consumer<[f32; 2]>, stop: &AtomicBool) -> Vec<f32> {
    let mut samples = Vec::new();
    loop {
        let stopping = stop.load(Ordering::Acquire);
        while let Ok(frame) = received.pop() {
            samples.push(frame[0]);
            samples.push(frame[1]);
        }
        if stopping {
            return samples;
        }
        thread::sleep(COLLECT_EVERY);
    }
}
