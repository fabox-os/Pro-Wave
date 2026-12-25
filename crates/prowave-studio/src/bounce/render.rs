//! The offline render of a bounce, made a step at a time. A thread runs it to its end (the
//! desktop); a browser, which has no threads, runs a slice of it in each frame of the
//! interface.
use super::frames_between;
use super::RENDER_BLOCK;
use super::SETTLE_LIMIT;
use super::SETTLE_STEP;
use crate::bounce_tail::Tail;
use crate::engine_sync::EngineSync;
use crate::i18n::tr;
pub use crate::model::Project;
use prowave_engine::Engine;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::AtomicU64;
use std::sync::atomic::Ordering;
use std::thread;
use std::time::Instant;

/// What one step did.
pub enum Step {
    /// The engine has not taken every change yet: try again in a moment.
    Waiting,
    /// A block was rendered.
    Rendered,
    /// The interleaved stereo frames, not clipped at full scale.
    Finished(Vec<f32>),
}

enum Phase {
    /// Everything the engine needs is applied while the transport stands still, then again
    /// with it playing.
    Settling {
        playing: bool,
    },
    Rendering,
    Tail(Tail),
}

/// A render in progress of `project` (a bounce's copy, its transport at the start) for `total`
/// frames, and with `tail` on until it is silent.
pub struct RenderJob {
    project: Project,
    sync: EngineSync,
    block: Vec<f32>,
    /// Grown as the frames come: reserving the whole bounce up front would cost a long song
    /// its full size before the first frame.
    samples: Vec<f32>,
    done: u64,
    total: u64,
    rate: u32,
    tail: bool,
    phase: Phase,
    /// When the engine must have taken the changes by.
    limit: Instant,
}

impl RenderJob {
    pub fn new(project: Project, rate: u32, total: u64, tail: bool) -> Result<Self, String> {
        let mut engine = Engine::offline(rate).map_err(|e| e.to_string())?;
        engine.keep_overs();
        engine.set_processing_threads(crate::audio_prefs::threads_in_force());
        let sync = EngineSync::new(engine, &project);
        Ok(Self {
            project,
            sync,
            block: vec![0f32; RENDER_BLOCK * 2],
            samples: Vec::new(),
            done: 0,
            total,
            rate,
            tail,
            phase: Phase::Settling { playing: false },
            limit: Instant::now() + SETTLE_LIMIT,
        })
    }

    /// The next step renders the song itself.
    pub fn rendering(&self) -> bool {
        matches!(self.phase, Phase::Rendering)
    }

    pub fn engine(&mut self) -> &mut Engine {
        &mut self.sync.engine
    }

    /// The frames of the bounced range rendered so far.
    pub fn frames_done(&self) -> u64 {
        self.done
    }

    /// Does the next piece of work.
    pub fn step(&mut self) -> Result<Step, String> {
        match &mut self.phase {
            Phase::Settling { playing } => {
                let playing = *playing;
                self.settle(playing)
            }
            Phase::Rendering => {
                if self.done >= self.total {
                    if !self.tail {
                        return Ok(Step::Finished(std::mem::take(&mut self.samples)));
                    }
                    self.phase = Phase::Tail(Tail::new(self.rate));
                    return Ok(Step::Rendered);
                }
                let frames = RENDER_BLOCK.min((self.total - self.done) as usize);
                let out = &mut self.block[..frames * 2];
                self.sync
                    .engine
                    .render_offline(out)
                    .map_err(|e| e.to_string())?;
                self.samples.extend_from_slice(out);
                self.done += frames as u64;
                Ok(Step::Rendered)
            }
            Phase::Tail(tail) => {
                self.sync
                    .engine
                    .render_offline(&mut self.block)
                    .map_err(|e| e.to_string())?;
                self.samples.extend_from_slice(&self.block);
                if tail.goes_on(&self.block) {
                    return Ok(Step::Rendered);
                }
                self.samples
                    .truncate((self.total + tail.kept_frames()) as usize * 2);
                Ok(Step::Finished(std::mem::take(&mut self.samples)))
            }
        }
    }

    /// Sends every change of the project the engine has not taken yet. The engine takes its
    /// queue only while it renders, so the block made meanwhile is thrown away (the transport
    /// is stopped, or at the start, so no time of the song passes in it).
    fn settle(&mut self, playing: bool) -> Result<Step, String> {
        if self.sync.settle(&mut self.project) {
            if playing {
                self.phase = Phase::Rendering;
            } else {
                self.project.playing = true;
                self.limit = Instant::now() + SETTLE_LIMIT;
                self.phase = Phase::Settling { playing: true };
            }
            return Ok(Step::Rendered);
        }
        if Instant::now() >= self.limit {
            return Err(
                tr("the engine did not take the project in time; no file was written").to_string(),
            );
        }
        self.sync
            .engine
            .render_offline(&mut self.block)
            .map_err(|e| e.to_string())?;
        Ok(Step::Waiting)
    }
}

/// Renders `project` to its end on the calling thread: see [`RenderJob`]. `rendered` counts the
/// frames done. `None` when `cancel` was set.
pub fn render(
    project: Project,
    sample_rate: u32,
    total: u64,
    tail: bool,
    rendered: &AtomicU64,
    cancel: &AtomicBool,
) -> Result<Option<Vec<f32>>, String> {
    // The live engine plays the loaded plug-ins meanwhile: this one gets copies.
    let _own_plugins = crate::hosted_plugins::private_instances();
    let mut job = RenderJob::new(project, sample_rate, total, tail)?;
    loop {
        if cancel.load(Ordering::Acquire) {
            return Ok(None);
        }
        match job.step()? {
            Step::Waiting => thread::sleep(SETTLE_STEP),
            Step::Rendered => rendered.store(job.frames_done(), Ordering::Relaxed),
            Step::Finished(samples) => return Ok(Some(samples)),
        }
    }
}

/// The interleaved stereo mix of `copy` from `start_beat` to `end_beat`, rendered offline for
/// analysis; `rendered` counts the frames done. `None` when `cancel` was set. Blocks: call it
/// from a worker thread.
pub fn offline_mix(
    mut copy: Project,
    start_beat: f64,
    end_beat: f64,
    sample_rate: u32,
    rendered: &AtomicU64,
    cancel: &AtomicBool,
) -> Result<Option<Vec<f32>>, String> {
    super::play_once(&mut copy, start_beat);
    let total = frames_between(&copy, start_beat, end_beat, sample_rate);
    let mix = render(copy, sample_rate, total, false, rendered, cancel)?;
    // As heard: the output stops at full scale.
    Ok(mix.map(|mut mix| {
        mix.iter_mut().for_each(|s| *s = s.clamp(-1.0, 1.0));
        mix
    }))
}
