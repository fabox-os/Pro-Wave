//! Independent browser audition on the device output, outside the project graph and capture.
//! Ownership follows the command queue's credit scheme: every accepted Start reserves one
//! fixed return slot, and only the UI thread drops returned buffers.
use crate::sample_file::{read_sample_limited, SampleData};
use rtrb::{Consumer, Producer, RingBuffer};
use std::{
    path::Path,
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc,
    },
};

/// Browser audition stops after at most this many source seconds.
pub const MAX_PREVIEW_SECONDS: f32 = 20.0;
/// Hard decoded stereo frame cap, even for unusually high sample rates (about 22 MiB).
pub const MAX_PREVIEW_FRAMES: usize = 2_880_000;
const MAX_PREVIEW_FILE_BYTES: u64 = 128 << 20;
const CREDITS: usize = 4;
const COMMANDS: usize = 32;

/// Decode a local browser audio file off the UI and audio threads (bounded duration/size).
/// Long files preview only their prefix. No playback or project mutation happens here.
pub fn read_preview(path: &Path) -> Result<SampleData, String> {
    read_sample_limited(
        path,
        MAX_PREVIEW_SECONDS,
        MAX_PREVIEW_FRAMES,
        MAX_PREVIEW_FILE_BYTES,
    )
}

struct Buffer {
    sample: SampleData,
    generation: u64,
}
enum Command {
    Start(Buffer, f32),
    Stop,
    Gain(f32),
}

pub(crate) struct PreviewQueue {
    tx: Producer<Command>,
    returned: Consumer<Buffer>,
    finished: Arc<AtomicU64>,
    credits: usize,
    serial: u64,
    requested: u64,
}
pub(crate) struct PreviewMixer {
    rx: Consumer<Command>,
    returned: Producer<Buffer>,
    finished: Arc<AtomicU64>,
    current: Option<Buffer>,
    position: f64,
    gain: f32,
}
pub(crate) fn preview_channel() -> (PreviewQueue, PreviewMixer) {
    let (tx, rx) = RingBuffer::new(COMMANDS);
    let (rt, returned) = RingBuffer::new(CREDITS);
    let finished = Arc::new(AtomicU64::new(0));
    (
        PreviewQueue {
            tx,
            returned,
            finished: finished.clone(),
            credits: CREDITS,
            serial: 0,
            requested: 0,
        },
        PreviewMixer {
            rx,
            returned: rt,
            finished,
            current: None,
            position: 0.0,
            gain: 0.0,
        },
    )
}
impl PreviewQueue {
    fn collect(&mut self) {
        while self.returned.pop().is_ok() {
            self.credits += 1;
        }
    }
    pub(crate) fn start(&mut self, mut sample: SampleData, gain: f32) -> Result<(), String> {
        self.collect();
        if self.credits == 0 {
            return Err("preview queue busy; try again".into());
        }
        if !(8_000..=384_000).contains(&sample.sample_rate) || sample.frames.is_empty() {
            return Err("invalid preview sample or sample rate".into());
        }
        if !gain.is_finite() {
            return Err("invalid preview gain".into());
        }
        let cap =
            ((MAX_PREVIEW_SECONDS * sample.sample_rate as f32) as usize).min(MAX_PREVIEW_FRAMES);
        sample.frames.truncate(cap);
        sample.frames.shrink_to_fit();
        // Direct callers can construct SampleData; do not let NaN or huge values poison the DAC.
        for frame in &mut sample.frames {
            for s in frame {
                *s = if s.is_finite() {
                    s.clamp(-1.0, 1.0)
                } else {
                    0.0
                };
            }
        }
        let generation = self.serial.wrapping_add(1).max(1);
        let cmd = Command::Start(Buffer { sample, generation }, gain.clamp(0.0, 1.0));
        self.tx
            .push(cmd)
            .map_err(|_| "preview command queue busy; try again".to_string())?;
        self.credits -= 1;
        self.serial = generation;
        self.requested = generation;
        Ok(())
    }
    pub(crate) fn stop(&mut self) -> bool {
        self.collect();
        if self.tx.push(Command::Stop).is_err() {
            return false;
        }
        self.requested = 0;
        true
    }
    pub(crate) fn gain(&mut self, gain: f32) -> bool {
        self.collect();
        gain.is_finite() && self.tx.push(Command::Gain(gain.clamp(0.0, 1.0))).is_ok()
    }
    /// A successfully queued start is immediately active, until the RT side retires that
    /// generation or the UI successfully queues Stop. Does not read the project transport.
    pub(crate) fn active(&self) -> bool {
        self.requested != 0 && self.finished.load(Ordering::Acquire) != self.requested
    }
}
impl PreviewMixer {
    fn retire(&mut self) {
        if let Some(buffer) = self.current.take() {
            let generation = buffer.generation;
            // Every accepted Start consumes one credit until this exact buffer returns, so this
            // ring cannot be full. In case of an invariant violation do not drop on the callback.
            if let Err(rtrb::PushError::Full(buffer)) = self.returned.push(buffer) {
                std::mem::forget(buffer);
                debug_assert!(false, "preview return-credit invariant violated");
            }
            self.finished.store(generation, Ordering::Release);
        }
        self.position = 0.0;
    }
    fn commands(&mut self) {
        // Fixed upper bound; UI can enqueue concurrently but never monopolize the callback.
        for _ in 0..COMMANDS {
            match self.rx.pop() {
                Ok(Command::Start(buffer, gain)) => {
                    self.retire();
                    self.current = Some(buffer);
                    self.gain = gain;
                }
                Ok(Command::Stop) => self.retire(),
                Ok(Command::Gain(gain)) => self.gain = gain,
                Err(_) => break,
            }
        }
    }
    /// Add device-only stereo preview after the core has already emitted capture/meter data.
    /// Linear interpolation preserves pitch/duration across source and output sample rates.
    pub(crate) fn mix(&mut self, out: &mut [f32], output_rate: u32) {
        self.commands();
        if output_rate == 0 {
            self.retire();
            return;
        }
        for frame in out.as_chunks_mut::<2>().0 {
            let Some(buffer) = &self.current else {
                break;
            };
            let sample = &buffer.sample;
            let i = self.position.floor() as usize;
            if i >= sample.frames.len() {
                self.retire();
                break;
            }
            let next = (i + 1).min(sample.frames.len() - 1);
            let fraction = (self.position - i as f64) as f32;
            let gain = self.gain;
            for (c, value) in frame.iter_mut().enumerate() {
                let a = sample.frames[i][c];
                let b = sample.frames[next][c];
                *value = (*value + gain * (a + (b - a) * fraction)).clamp(-1.0, 1.0);
            }
            self.position += f64::from(sample.sample_rate) / f64::from(output_rate);
            if self.position >= sample.frames.len() as f64 {
                self.retire();
            }
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    fn data(frames: &[[f32; 2]], rate: u32) -> SampleData {
        SampleData::new(frames.to_vec(), rate)
    }
    #[test]
    fn resampling_preserves_stereo_time_and_returns_finished_buffer_without_allocating() {
        let (mut ui, mut rt) = preview_channel();
        ui.start(data(&[[0., 0.], [0.5, -0.5], [1., -1.]], 24000), 0.5)
            .unwrap();
        assert!(ui.active());
        let mut out = [0.0; 14];
        assert_no_alloc::assert_no_alloc(|| rt.mix(&mut out, 48000));
        assert_eq!(
            out,
            [0., 0., 0.125, -0.125, 0.25, -0.25, 0.375, -0.375, 0.5, -0.5, 0.5, -0.5, 0., 0.]
        );
        assert!(!ui.active());
        ui.collect();
        assert_eq!(ui.credits, CREDITS);
    }
    #[test]
    fn replacement_and_stop_are_audition_only_and_reclaim_every_buffer() {
        let (mut ui, mut rt) = preview_channel();
        for _ in 0..CREDITS {
            ui.start(data(&[[0.5, -0.5]; 16], 48000), 1.0).unwrap();
        }
        assert!(ui.start(data(&[[1., 1.]], 48000), 1.).is_err());
        let mut out = [0.1; 2];
        assert_no_alloc::assert_no_alloc(|| rt.mix(&mut out, 48000));
        assert_eq!(out, [0.6, -0.4]);
        assert!(ui.gain(0.0));
        let mut out = [0.1; 2];
        assert_no_alloc::assert_no_alloc(|| rt.mix(&mut out, 48000));
        assert_eq!(out, [0.1, 0.1]);
        assert!(ui.stop());
        assert!(!ui.active());
        assert_no_alloc::assert_no_alloc(|| rt.mix(&mut out, 48000));
        ui.collect();
        assert_eq!(ui.credits, CREDITS);
        ui.start(data(&[[0.2, 0.3]], 48000), 1.0).unwrap();
        assert_no_alloc::assert_no_alloc(|| rt.mix(&mut out, 48000));
        assert!(!ui.active());
    }
    #[test]
    fn nonfinite_data_is_sanitized_and_combined_output_is_clipped() {
        let (mut ui, mut rt) = preview_channel();
        assert!(ui.start(data(&[[1., 1.]], 4000), 0.5).is_err());
        assert!(ui.start(data(&[[1., 1.]], 48000), f32::NAN).is_err());
        ui.start(data(&[[f32::NAN, 99.], [-99., f32::INFINITY]], 48000), 9.0)
            .unwrap();
        let mut out = [0.4; 4];
        assert_no_alloc::assert_no_alloc(|| rt.mix(&mut out, 48000));
        assert_eq!(out, [0.4, 1., -0.6, 0.4]);
    }
}
