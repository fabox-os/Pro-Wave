//! The offline render a master is made from: the song is played through once, and the room
//! hands out its bed, its objects and where they are, block by block.
use super::frames_between;
use super::render::RenderJob;
use super::render::Step;
use super::RENDER_BLOCK;
use super::SETTLE_STEP;
pub use crate::model::Project;
use prowave_engine::Command;
use prowave_engine::SpatialCapture;
use prowave_engine::SpatialCommand;
use rtrb::Consumer;
use rtrb::RingBuffer;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::AtomicU64;
use std::sync::atomic::Ordering;
use std::sync::Arc;

/// Renders `copy` (Atmos on, with `objects` object channels) from its start to `end_beat`.
/// `each` is given whole frames of [`SpatialCapture::width`] values, in order. Returns the
/// frames of the song, or `None` when `cancel` was set. Blocks: call it from a worker thread.
pub fn capture_master(
    mut copy: Project,
    end_beat: f64,
    rate: u32,
    objects: usize,
    each: &mut dyn FnMut(&[f32]) -> Result<(), String>,
    rendered: &AtomicU64,
    cancel: &AtomicBool,
) -> Result<Option<u64>, String> {
    super::play_once(&mut copy, 0.0);
    let total = frames_between(&copy, 0.0, end_beat, rate);
    // The live engine plays the loaded plug-ins meanwhile: this one gets copies.
    let _own_plugins = crate::hosted_plugins::private_instances();
    let mut job = RenderJob::new(copy, rate, total, false)?;
    let width = SpatialCapture::width(objects);
    let dropped = Arc::new(AtomicU64::new(0));
    let mut ring: Option<Consumer<f32>> = None;
    let mut block = Vec::new();
    loop {
        if cancel.load(Ordering::Acquire) {
            return Ok(None);
        }
        // Asked for before the first block of the song, which the engine takes it with.
        if job.rendering() && ring.is_none() {
            let (frames, taken) = RingBuffer::new(width * RENDER_BLOCK * 4);
            let capture = SpatialCapture {
                frames,
                objects,
                dropped: Arc::clone(&dropped),
            };
            let command = SpatialCommand::Capture(Some(Box::new(capture)));
            if !job.engine().send(Command::Spatial(command)) {
                return Err("the engine did not take the render".into());
            }
            ring = Some(taken);
        }
        let step = job.step()?;
        if let Some(ring) = ring.as_mut() {
            block.clear();
            let whole = ring.slots() / width * width;
            block.extend(std::iter::from_fn(|| ring.pop().ok()).take(whole));
            if !block.is_empty() {
                each(&block)?;
            }
        }
        match step {
            Step::Waiting => std::thread::sleep(SETTLE_STEP),
            Step::Rendered => rendered.store(job.frames_done(), Ordering::Relaxed),
            Step::Finished(_) => break,
        }
    }
    if dropped.load(Ordering::Relaxed) > 0 {
        return Err("the render lost frames; no file was written".into());
    }
    Ok(Some(total))
}
