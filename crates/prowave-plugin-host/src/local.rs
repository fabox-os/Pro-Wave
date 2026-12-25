//! A plug-in loaded in this process, seen from the main thread and from the audio thread.

use crate::changes::{Change, Changes};
use crate::midi::Events;
use crate::side::SideBuffer;
use crate::{Backend, Block, MidiEvent, ParamInfo, PluginInfo, SongPosition, QUEUE};
use std::cell::UnsafeCell;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

/// The longest block a plug-in in this process is played with (see [`crate::load`]).
const MAX_SIDE_BLOCK: usize = 8192;

/// What the audio thread keeps for one plug-in.
struct AudioSide {
    moves: rtrb::Consumer<(u32, f32)>,
    /// The moves of the next block: automation's, at their frames, and then the knobs'.
    changes: Changes,
    /// Where the song is at the next block's first frame.
    position: SongPosition,
    /// The notes and controllers of the next block (instruments).
    events: Events,
    /// The next block's side chain, for a plug-in that has the input.
    side: Option<SideBuffer>,
}

/// A parameter's position, as the main thread knows it and as the plug-in last gave it. The two
/// differ until a move reaches the plug-in, or for good when its controller does not keep it
/// (DPF's VST3 wrapper always answers 0 for the first parameter of a plug-in that takes MIDI).
#[derive(Clone, Copy)]
struct Position {
    known: f32,
    said: f32,
}

impl Position {
    fn of(backend: &dyn Backend, index: usize) -> Self {
        let value = backend.main_param(index);
        Self {
            known: value,
            said: value,
        }
    }

    /// What the plug-in says now: the new position if the plug-in itself moved the parameter.
    fn hear(&mut self, now: f32) -> Option<f32> {
        let changed = (now - self.said).abs() > 1e-6 && (now - self.known).abs() > 1e-6;
        self.said = now;
        if changed {
            self.known = now;
        }
        changed.then_some(now)
    }
}

struct Shared {
    backend: Box<dyn Backend>,
    info: PluginInfo,
    params: Vec<ParamInfo>,
    values: Mutex<Vec<Position>>,
    to_audio: Mutex<rtrb::Producer<(u32, f32)>>,
    audio: UnsafeCell<AudioSide>,
    latency: AtomicUsize,
}

// SAFETY: `backend` is used from two threads the way its format allows (see `Backend`), and
// `audio` only by the one `Processor` being played: the engine plays one handle at a time, and
// `Processor::process` takes `&mut self`.
unsafe impl Send for Shared {}
// SAFETY: as above; everything else in `Shared` is a `Mutex`, an atomic or immutable.
unsafe impl Sync for Shared {}

/// A loaded plug-in, for the main thread: its parameters, its state, its latency.
#[derive(Clone)]
pub(crate) struct LocalInstance(Arc<Shared>);

/// A loaded plug-in, for the audio thread. Cloning gives another handle on the same plug-in;
/// only one may be played at a time.
#[derive(Clone)]
pub(crate) struct LocalProcessor(Arc<Shared>);

impl LocalInstance {
    pub(crate) fn new(backend: Box<dyn Backend>, info: PluginInfo) -> Self {
        let params = backend.params();
        let values = (0..params.len())
            .map(|i| Position::of(&*backend, i))
            .collect();
        let (tx, rx) = rtrb::RingBuffer::new(QUEUE);
        let latency = backend.main_latency();
        let side = backend
            .main_has_side_chain()
            .then(|| SideBuffer::new(MAX_SIDE_BLOCK));
        Self(Arc::new(Shared {
            backend,
            info,
            params,
            values: Mutex::new(values),
            to_audio: Mutex::new(tx),
            audio: UnsafeCell::new(AudioSide {
                moves: rx,
                changes: Changes::default(),
                position: SongPosition::default(),
                events: Events::default(),
                side,
            }),
            latency: AtomicUsize::new(latency),
        }))
    }

    pub fn info(&self) -> &PluginInfo {
        &self.0.info
    }

    /// The parameters, in the plug-in's order.
    pub fn params(&self) -> &[ParamInfo] {
        &self.0.params
    }

    /// The position (0..=1) of parameter `index` (0 when there is none).
    pub fn param(&self, index: usize) -> f32 {
        self.0
            .values
            .lock()
            .ok()
            .and_then(|v| v.get(index).map(|p| p.known))
            .unwrap_or(0.0)
    }

    /// Moves parameter `index` to position `norm` (0..=1). The sound follows at the next block.
    pub fn set_param(&self, index: usize, norm: f32) {
        if index >= self.0.params.len() || !norm.is_finite() {
            return;
        }
        let norm = norm.clamp(0.0, 1.0);
        self.0.backend.main_set_param(index, norm);
        if let Ok(mut values) = self.0.values.lock() {
            values[index] = Position {
                known: norm,
                said: self.0.backend.main_param(index),
            };
        }
        if let Ok(mut tx) = self.0.to_audio.lock() {
            // A full queue drops the move: the audio thread is not running, and the next move
            // of the same knob will carry the value.
            let _ = tx.push((index as u32, norm));
        }
    }

    /// How the plug-in writes parameter `index` at its position now.
    pub fn param_text(&self, index: usize) -> String {
        if index >= self.0.params.len() {
            return String::new();
        }
        self.0.backend.main_text(index, self.param(index))
    }

    /// The plug-in's own delay in samples.
    pub fn latency_samples(&self) -> usize {
        self.0.latency.load(Ordering::Relaxed)
    }

    /// Everything the plug-in wants in a project file, or `None` if it has no state to give.
    pub fn save_state(&self) -> Option<Vec<u8>> {
        self.0.backend.main_save()
    }

    /// Puts back a state made by [`Instance::save_state`]. Returns whether the plug-in took it.
    pub fn load_state(&self, state: &[u8]) -> bool {
        let ok = self.0.backend.main_load(state);
        if let Ok(mut values) = self.0.values.lock() {
            for (i, v) in values.iter_mut().enumerate() {
                *v = Position::of(&*self.0.backend, i);
            }
        }
        self.0
            .latency
            .store(self.0.backend.main_latency(), Ordering::Relaxed);
        ok
    }

    /// Call often on the main thread (once a frame): the plug-in's main-thread work.
    pub fn idle(&self) {
        self.0.backend.main_idle();
        self.0
            .latency
            .store(self.0.backend.main_latency(), Ordering::Relaxed);
    }

    /// The parameters whose position is not what the main thread last knew (the plug-in's own
    /// window moved them, a state was loaded, automation played), with the new position.
    /// Parameters for which `skip` is true are left for a later call.
    pub(crate) fn refresh(&self, skip: impl Fn(usize) -> bool) -> Vec<(usize, f32)> {
        let mut moved = Vec::new();
        if let Ok(mut values) = self.0.values.lock() {
            for (i, position) in values.iter_mut().enumerate() {
                if skip(i) {
                    continue;
                }
                if let Some(now) = position.hear(self.0.backend.main_param(i)) {
                    moved.push((i, now));
                }
            }
        }
        moved
    }

    pub(crate) fn backend(&self) -> &dyn Backend {
        &*self.0.backend
    }

    pub(crate) fn has_side_chain(&self) -> bool {
        self.0.backend.main_has_side_chain()
    }

    pub(crate) fn extra_outputs(&self) -> usize {
        self.0.backend.main_extra_outputs()
    }

    /// The handle the audio thread plays.
    pub fn processor(&self) -> LocalProcessor {
        LocalProcessor(Arc::clone(&self.0))
    }
}

impl LocalProcessor {
    fn audio(&mut self) -> &mut AudioSide {
        // SAFETY: only the audio thread reaches `audio`, through the one handle being played
        // (see `Shared`), and `&mut self` keeps this handle to one caller.
        unsafe { &mut *self.0.audio.get() }
    }

    /// One block in place. `left` and `right` must have the same length, at most the block
    /// size given to [`load`]. No allocation, no lock.
    pub fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        let shared = Arc::as_ptr(&self.0);
        let audio = self.audio();
        while !audio.changes.is_full() {
            let Ok((index, norm)) = audio.moves.pop() else {
                break;
            };
            audio.changes.push(Change {
                offset: 0,
                index,
                norm,
            });
        }
        let frames = left.len().min(right.len());
        // SAFETY: `shared` points into the `Arc` this handle holds.
        let backend = unsafe { &(*shared).backend };
        let block = Block {
            changes: audio.changes.block(frames),
            events: audio.events.block(frames),
            pos: &audio.position,
            side: audio.side.as_mut().and_then(|s| s.take(frames)),
        };
        backend.process(&mut left[..frames], &mut right[..frames], &block);
        audio.changes.clear();
        audio.events.clear();
    }

    /// The side chain's signal for the next block, on the audio thread.
    pub fn set_side_chain(&mut self, left: &[f32], right: &[f32]) {
        if let Some(side) = self.audio().side.as_mut() {
            side.set(left, right);
        }
    }

    pub(crate) fn has_side_chain(&self) -> bool {
        self.0.backend.main_has_side_chain()
    }

    pub(crate) fn extra_outputs(&self) -> usize {
        self.0.backend.main_extra_outputs()
    }

    pub(crate) fn extra_output(&self, pair: usize, left: &mut [f32], right: &mut [f32]) {
        self.0.backend.extra_output(pair, left, right);
    }

    /// A note or controller for the next block, on the audio thread.
    pub fn send_midi(&mut self, event: MidiEvent) {
        self.audio().events.push(event);
    }

    /// Where the song is at the next block's first frame (see [`SongPosition`]).
    pub fn set_position(&mut self, pos: &SongPosition) {
        self.audio().position = pos.sanitized();
    }

    /// Automation, on the audio thread: parameter `index` goes to position `norm` at frame
    /// `offset` of the next block.
    pub fn set_param_at(&mut self, offset: u32, index: usize, norm: f32) {
        if index >= self.0.params.len() || !norm.is_finite() {
            return;
        }
        self.audio().changes.push(Change {
            offset,
            index: index as u32,
            norm: norm.clamp(0.0, 1.0),
        });
    }

    pub fn latency_samples(&self) -> usize {
        self.0.latency.load(Ordering::Relaxed)
    }

    pub(crate) fn format(&self) -> crate::Format {
        self.0.info.format
    }

    /// Clears the plug-in's memory (tails, filter state).
    pub fn reset(&mut self) {
        self.0.backend.reset();
    }
}

#[cfg(test)]
mod tests {
    use super::Position;

    fn at(value: f32) -> Position {
        Position {
            known: value,
            said: value,
        }
    }

    #[test]
    fn only_the_plug_ins_own_moves_are_reported() {
        // The host set 0.75; the plug-in has not caught up, then does.
        let mut set = Position {
            known: 0.75,
            said: 0.0,
        };
        assert_eq!(set.hear(0.0), None, "no snap back before the move arrives");
        assert_eq!(set.hear(0.75), None);
        assert_eq!(set.known, 0.75);
        // Its own window then moves it, and back.
        assert_eq!(set.hear(0.2), Some(0.2));
        assert_eq!(set.hear(0.2), None);
        assert_eq!(set.hear(0.75), Some(0.75));
        // A switch rounds what it was given.
        let mut switch = Position {
            known: 0.75,
            said: 0.0,
        };
        assert_eq!(switch.hear(1.0), Some(1.0));
        assert_eq!(at(0.5).hear(0.5), None);
    }
}
