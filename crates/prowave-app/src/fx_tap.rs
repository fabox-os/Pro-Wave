//! Listens to one effect for the window that shows its analyzer: Channel EQ's spectrum and
//! Match EQ's learning. A window asks every frame it is open; this opens the engine's tap,
//! collects what arrives and closes the tap again when nobody asked.

use crate::engine_sync::EngineSync;
use prowave_engine::{CaptureSink, Command, FxTap};
use rtrb::RingBuffer;
use std::collections::VecDeque;
use std::sync::atomic::AtomicU64;
use std::sync::Arc;

/// Samples kept for an analyzer's window.
pub(crate) const HISTORY: usize = 8_192;

struct Open {
    at: (u16, u8),
    frames: rtrb::Consumer<[f32; 2]>,
}

#[derive(Default)]
pub(crate) struct Tap {
    want: Option<(u16, u8)>,
    open: Option<Open>,
    /// The last [`HISTORY`] samples: what the effect heard, and its side chain or output.
    input: VecDeque<f32>,
    other: VecDeque<f32>,
    /// What arrived since the previous frame.
    fresh: Vec<[f32; 2]>,
    rate: f32,
}

impl Tap {
    /// Asks, for this frame, to listen to the effect in `slot` of the strip `ti` (the Stereo
    /// Out strip has its own number).
    pub(crate) fn listen(&mut self, ti: usize, slot: usize) {
        let track = if ti == crate::mixer::MASTER_STRIP {
            prowave_engine::MASTER_TRACK
        } else {
            u16::try_from(ti).unwrap_or(u16::MAX - 1)
        };
        self.want = Some((track, slot as u8));
    }

    pub(crate) fn input(&self) -> &VecDeque<f32> {
        &self.input
    }

    pub(crate) fn other(&self) -> &VecDeque<f32> {
        &self.other
    }

    /// The samples of this frame: `[input, side chain or output]`.
    pub(crate) fn fresh(&self) -> &[[f32; 2]] {
        &self.fresh
    }

    /// The sample rate of the samples (0 without an engine).
    pub(crate) fn rate(&self) -> f32 {
        self.rate
    }

    /// Once a frame, after the windows drew: follows what they asked for.
    pub(crate) fn update(&mut self, sync: Option<&mut EngineSync>) {
        let want = self.want.take();
        self.fresh.clear();
        let Some(sync) = sync else {
            self.open = None;
            return;
        };
        self.rate = sync.engine.sample_rate() as f32;
        // A new audio device makes a new engine, whose old ring is left without a writer.
        let stale = self
            .open
            .as_ref()
            .is_some_and(|o| Some(o.at) != want || o.frames.is_abandoned());
        if stale {
            self.open = None;
            sync.engine.send(Command::SetFxTap(None));
            self.input.clear();
            self.other.clear();
        }
        if let (None, Some((track, slot))) = (&self.open, want) {
            let (frames, received) = RingBuffer::new(1 << 16);
            let sink = CaptureSink {
                frames,
                dropped: Arc::new(AtomicU64::new(0)),
            };
            let tap = Box::new(FxTap { track, slot, sink });
            if sync.engine.send(Command::SetFxTap(Some(tap))) {
                self.open = Some(Open {
                    at: (track, slot),
                    frames: received,
                });
            }
        }
        let Some(mut open) = self.open.take() else {
            return;
        };
        while let Ok(frame) = open.frames.pop() {
            self.push(frame);
        }
        self.open = Some(open);
    }

    /// Takes in one frame of samples.
    pub(crate) fn push(&mut self, [input, other]: [f32; 2]) {
        for (history, x) in [(&mut self.input, input), (&mut self.other, other)] {
            if history.len() == HISTORY {
                history.pop_front();
            }
            history.push_back(x);
        }
        self.fresh.push([input, other]);
    }
}
