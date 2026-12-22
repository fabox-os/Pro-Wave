//! The audio thread's handle on a plug-in in its own process: one block at a time through the
//! shared memory. No allocation, no lock.

use super::remote::Remote;
use super::MAX_BLOCK;
use crate::changes::{Change, Changes};
use crate::midi::Events;
use crate::side::SideBuffer;
use crate::{Format, MidiEvent, SongPosition};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// How long the audio thread waits for a block before it passes dry.
pub(super) const WAIT: Duration = Duration::from_millis(40);
/// How long an offline render waits for one block. Offline nothing is real time, so the wait
/// is as long as the plug-in needs; this cap only stops a plug-in that has hung (without dying)
/// from holding the render forever. A plug-in that died is given up at once.
const OFFLINE_WAIT: Duration = Duration::from_secs(30);

/// What the audio thread keeps for the plug-in.
#[derive(Default)]
pub(super) struct AudioSide {
    /// A block was not answered in time; none is sent until the plug-in has caught up.
    behind: bool,
    changes: Changes,
    events: Events,
    /// Where the song is at the next block's first frame.
    position: SongPosition,
    /// The next block's side chain, for a plug-in that has the input.
    pub(super) side: Option<SideBuffer>,
    /// Frames of the last block that came back: its extra outputs are there to read.
    answered: usize,
}

#[derive(Clone)]
pub(crate) struct RemoteProcessor(Arc<Remote>);

impl RemoteProcessor {
    pub(crate) fn new(remote: &Arc<Remote>) -> Self {
        Self(Arc::clone(remote))
    }

    fn audio(&mut self) -> &mut AudioSide {
        // SAFETY: only the audio thread reaches `audio`, through the one handle being played
        // (see `Remote`), and `&mut self` keeps this handle to one caller.
        unsafe { &mut *self.0.audio.get() }
    }

    pub(crate) fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        let remote = Arc::as_ptr(&self.0);
        let audio = self.audio();
        audio.answered = 0;
        // SAFETY: `remote` points into the `Arc` this handle holds.
        let remote = unsafe { &*remote };
        let shared = remote.map.get();
        let frames = left.len().min(right.len()).min(MAX_BLOCK);
        if frames == 0 || remote.crashed() {
            // Notes for a plug-in that is not there are not kept for later.
            audio.events.clear();
            return;
        }
        let asked = shared.asked.load(Ordering::Relaxed);
        if audio.behind {
            if shared.done.load(Ordering::Acquire) != asked {
                // The block is not sent: its moves go with a later one, in their order.
                audio.changes.flatten();
                return;
            }
            audio.behind = false;
        }
        let changes = audio.changes.block(frames);
        for (slot, change) in shared.changes.iter().zip(changes) {
            slot[0].store(change.index, Ordering::Relaxed);
            slot[1].store(change.norm.to_bits(), Ordering::Relaxed);
            slot[2].store(change.offset, Ordering::Relaxed);
        }
        shared
            .change_count
            .store(changes.len() as u32, Ordering::Relaxed);
        audio.changes.clear();
        let events = audio.events.block(frames);
        for (slot, event) in shared.events.iter().zip(events) {
            slot.store(event.to_word(), Ordering::Relaxed);
        }
        shared
            .event_count
            .store(events.len() as u32, Ordering::Relaxed);
        audio.events.clear();
        for (i, (l, r)) in left.iter().zip(right.iter()).enumerate().take(frames) {
            shared.audio[0][i].store(l.to_bits(), Ordering::Relaxed);
            shared.audio[1][i].store(r.to_bits(), Ordering::Relaxed);
        }
        let side = audio.side.as_mut().and_then(|s| s.take(frames));
        if let Some(side) = side {
            for (channel, samples) in shared.side.iter().zip(side) {
                for (slot, sample) in channel.iter().zip(samples) {
                    slot.store(sample.to_bits(), Ordering::Relaxed);
                }
            }
        }
        shared.side_frames.store(
            if side.is_some() { frames as u32 } else { 0 },
            Ordering::Relaxed,
        );
        for (slot, word) in shared.position.iter().zip(audio.position.to_words()) {
            slot.store(word, Ordering::Relaxed);
        }
        shared.frames.store(frames as u32, Ordering::Relaxed);
        let asked = asked.wrapping_add(1);
        shared.asked.store(asked, Ordering::Release);
        remote.wake.post();

        // The answer takes about a thread switch: spin, looking at the clock now and then.
        // Offline, nothing is real time: the wait yields the processor instead, and only a
        // plug-in that has died (or hung for `OFFLINE_WAIT`) is given up.
        let started = Instant::now();
        let mut spins = 0u32;
        let offline = remote.offline.load(Ordering::Relaxed);
        while shared.done.load(Ordering::Acquire) != asked {
            if offline {
                std::thread::yield_now();
            } else {
                std::hint::spin_loop();
            }
            spins = spins.wrapping_add(1);
            if spins.is_multiple_of(256) {
                let limit = if offline { OFFLINE_WAIT } else { WAIT };
                if started.elapsed() > limit || remote.crashed() {
                    audio.behind = true;
                    return;
                }
            }
        }
        for (i, (l, r)) in left
            .iter_mut()
            .zip(right.iter_mut())
            .enumerate()
            .take(frames)
        {
            let (a, b) = (
                f32::from_bits(shared.audio[0][i].load(Ordering::Relaxed)),
                f32::from_bits(shared.audio[1][i].load(Ordering::Relaxed)),
            );
            // Whatever the other process wrote, only sound goes on.
            *l = if a.is_finite() { a } else { 0.0 };
            *r = if b.is_finite() { b } else { 0.0 };
        }
        audio.answered = frames;
    }

    pub(crate) fn extra_outputs(&self) -> usize {
        self.0.extra_outputs()
    }

    /// Extra output pair `pair` of the last block; silence if that block passed dry.
    pub(crate) fn extra_output(&self, pair: usize, left: &mut [f32], right: &mut [f32]) {
        left.fill(0.0);
        right.fill(0.0);
        // SAFETY: as in `audio`; the audio thread reads between its own blocks.
        let frames = unsafe { &*self.0.audio.get() }.answered;
        let channels = self.0.map.get().extra.get(pair);
        let Some(channels) = channels.filter(|_| pair < self.0.extra_outputs()) else {
            return;
        };
        for (out, slots) in [left, right].into_iter().zip(channels) {
            for (sample, slot) in out.iter_mut().zip(slots).take(frames) {
                let value = f32::from_bits(slot.load(Ordering::Relaxed));
                *sample = if value.is_finite() { value } else { 0.0 };
            }
        }
    }

    pub(crate) fn set_offline(&mut self, offline: bool) {
        self.0.offline.store(offline, Ordering::Relaxed);
    }

    pub(crate) fn has_side_chain(&self) -> bool {
        self.0.has_side_chain()
    }

    pub(crate) fn set_side_chain(&mut self, left: &[f32], right: &[f32]) {
        if let Some(side) = self.audio().side.as_mut() {
            side.set(left, right);
        }
    }

    pub(crate) fn set_position(&mut self, pos: &SongPosition) {
        self.audio().position = pos.sanitized();
    }

    pub(crate) fn send_midi(&mut self, event: MidiEvent) {
        self.audio().events.push(event);
    }

    pub(crate) fn set_param_at(&mut self, offset: u32, index: usize, norm: f32) {
        if index >= self.0.params.len() || !norm.is_finite() {
            return;
        }
        self.audio().changes.push(Change {
            offset,
            index: index as u32,
            norm: norm.clamp(0.0, 1.0),
        });
    }

    pub(crate) fn format(&self) -> Format {
        self.0.info().format
    }

    pub(crate) fn latency_samples(&self) -> usize {
        self.0.latency_samples()
    }

    pub(crate) fn reset(&mut self) {
        self.0.map.get().reset.store(1, Ordering::Release);
    }
}
