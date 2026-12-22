//! Dolby Atmos in the core: the strips that play to the Stereo Out go into the room
//! ([`prowave_spatial::Scene`]), whose headphone or stereo monitoring is what is heard. A
//! render for an ADM file takes the bed and the objects themselves through a ring.

use super::{EngineCore, Garbage};
use crate::pan::pan_gains;
use prowave_spatial::{Scene, Setup, BED_CHANNELS};
use rtrb::Producer;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

/// Values per object in a captured frame: its sample, then where it is (x, y, z).
pub const CAPTURE_PER_OBJECT: usize = 4;

/// Where a master's frames go: for every sample, the ten channels of the bed and then
/// [`CAPTURE_PER_OBJECT`] values for each of the `objects` object channels.
pub struct SpatialCapture {
    pub frames: Producer<f32>,
    pub objects: usize,
    /// Frames the ring had no room for.
    pub dropped: Arc<AtomicU64>,
}

impl SpatialCapture {
    /// Values in one frame.
    pub fn width(objects: usize) -> usize {
        BED_CHANNELS + objects * CAPTURE_PER_OBJECT
    }
}

/// What [`super::Command::Spatial`] takes; what it replaced comes back the same way to be
/// dropped off the audio thread.
pub enum SpatialCommand {
    Setup(Box<Setup>),
    Capture(Option<Box<SpatialCapture>>),
}

pub(super) struct Spatial {
    scene: Scene,
    capture: Option<Box<SpatialCapture>>,
}

impl Spatial {
    pub(super) fn new(sample_rate: f32) -> Self {
        Self {
            scene: Scene::new(super::MAX_TRACKS, sample_rate),
            capture: None,
        }
    }

    /// Whether the strips go into the room instead of straight to the Stereo Out.
    pub(super) fn active(&self) -> bool {
        self.scene.active()
    }

    /// One sample of a strip that plays to the Stereo Out, into `out` or into the room.
    #[inline]
    pub(super) fn emit(&mut self, strip: usize, l: f64, r: f64, out: &mut (f64, f64)) {
        if self.scene.active() {
            self.scene.place(strip, l as f32, r as f32);
        } else {
            out.0 += l;
            out.1 += r;
        }
    }

    /// Ends the sample: what the room's monitoring plays goes into `out`.
    #[inline]
    pub(super) fn finish(&mut self, out: &mut (f64, f64)) {
        if !self.scene.active() {
            return;
        }
        let (l, r) = self.scene.finish();
        out.0 += f64::from(l);
        out.1 += f64::from(r);
        let Some(capture) = self.capture.as_mut() else {
            return;
        };
        if capture.frames.slots() < SpatialCapture::width(capture.objects) {
            capture.dropped.fetch_add(1, Ordering::Relaxed);
            return;
        }
        let frame = self.scene.frame();
        // The room was checked above, so no push fails.
        for v in frame.bed {
            let _ = capture.frames.push(v);
        }
        for (i, v) in frame.objects.iter().enumerate().take(capture.objects) {
            let _ = capture.frames.push(*v);
            for at in self.scene.object_position(i) {
                let _ = capture.frames.push(at);
            }
        }
    }

    pub(super) fn move_to(&mut self, strip: usize, axis: u8, value: f32) {
        self.scene.move_to(strip, usize::from(axis), value);
    }

    pub(super) fn forget_moves(&mut self) {
        self.scene.forget_moves();
    }
}

impl EngineCore {
    /// The gains of strip `i`: an Atmos panner places it without its pan knob.
    pub(super) fn strip_law(&self, i: usize, gain: f32, pan: f32) -> [f32; 4] {
        if self.spatial.scene.ignores_pan(i) {
            pan_gains(gain, 0.0, None)
        } else {
            pan_gains(gain, pan, self.pan_width[i])
        }
    }

    pub(super) fn take_spatial(&mut self, command: SpatialCommand) {
        let old = match command {
            SpatialCommand::Setup(setup) => {
                let old = self.spatial.scene.set(setup);
                self.auto_state.reset();
                self.rebuild_mix(true, None);
                SpatialCommand::Setup(old)
            }
            SpatialCommand::Capture(capture) => {
                match std::mem::replace(&mut self.spatial.capture, capture) {
                    Some(old) => SpatialCommand::Capture(Some(old)),
                    None => SpatialCommand::Capture(None),
                }
            }
        };
        let _ = self.trash.push(Garbage::Spatial(old));
    }
}
