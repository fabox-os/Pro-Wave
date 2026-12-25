//! The plug-in handles the rest of Pro Wave holds: [`Instance`] on the main thread and
//! [`Processor`] on the audio thread, over a plug-in in this process or in its own.

use crate::local::{LocalInstance, LocalProcessor};
#[cfg(any(unix, windows))]
use crate::sandbox::{Remote, RemoteProcessor};
use crate::{Backend, Format, MidiEvent, ParamInfo, PluginInfo, SongPosition};
#[cfg(any(unix, windows))]
use std::sync::Arc;

#[derive(Clone)]
enum Kind {
    Local(LocalInstance),
    #[cfg(any(unix, windows))]
    Remote(Arc<Remote>),
}

/// What [`Instance::revive`] did about a plug-in whose process ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Revival {
    /// The plug-in runs (or runs in this process, where a crash cannot be survived).
    NotNeeded,
    /// Its process is being started again, in the background.
    Starting,
    /// It ended too often; it stays off until the caller loads it anew.
    GaveUp,
}

/// A loaded plug-in, for the main thread: its parameters, its state, its latency, its window.
/// It runs inside Pro Wave ([`load`](crate::load)) or in a process of its own
/// ([`load_sandboxed`](crate::load_sandboxed)).
#[derive(Clone)]
pub struct Instance(Kind);

enum ProcessorKind {
    Local(LocalProcessor),
    #[cfg(any(unix, windows))]
    Remote(RemoteProcessor),
}

/// A loaded plug-in, for the audio thread. Cloning gives another handle on the same plug-in;
/// only one may be played at a time.
pub struct Processor(ProcessorKind);

impl Clone for Processor {
    fn clone(&self) -> Self {
        Processor(match &self.0 {
            ProcessorKind::Local(p) => ProcessorKind::Local(p.clone()),
            #[cfg(any(unix, windows))]
            ProcessorKind::Remote(p) => ProcessorKind::Remote(p.clone()),
        })
    }
}

macro_rules! each {
    ($self:expr, $x:ident => $body:expr) => {
        match &$self.0 {
            Kind::Local($x) => $body,
            #[cfg(any(unix, windows))]
            Kind::Remote($x) => $body,
        }
    };
}

macro_rules! each_processor {
    ($self:expr, $x:ident => $body:expr) => {
        match $self {
            ProcessorKind::Local($x) => $body,
            #[cfg(any(unix, windows))]
            ProcessorKind::Remote($x) => $body,
        }
    };
}

/// Something only a plug-in in its own process has; `other` for one in this process.
macro_rules! remote {
    ($self:expr, $x:ident => $body:expr, $other:expr) => {
        match &$self.0 {
            Kind::Local(_) => $other,
            #[cfg(any(unix, windows))]
            Kind::Remote($x) => $body,
        }
    };
}

impl Instance {
    pub(crate) fn local_new(backend: Box<dyn Backend>, info: PluginInfo) -> Self {
        Instance(Kind::Local(LocalInstance::new(backend, info)))
    }

    #[cfg(any(unix, windows))]
    pub(crate) fn remote(remote: Arc<Remote>) -> Self {
        Instance(Kind::Remote(remote))
    }

    pub(crate) fn local(&self) -> Option<&LocalInstance> {
        match &self.0 {
            Kind::Local(local) => Some(local),
            #[cfg(any(unix, windows))]
            Kind::Remote(_) => None,
        }
    }

    pub fn info(&self) -> &PluginInfo {
        each!(self, x => x.info())
    }

    /// The parameters, in the plug-in's order.
    pub fn params(&self) -> &[ParamInfo] {
        each!(self, x => x.params())
    }

    /// The position (0..=1) of parameter `index` (0 when there is none).
    pub fn param(&self, index: usize) -> f32 {
        each!(self, x => x.param(index))
    }

    /// Moves parameter `index` to position `norm` (0..=1). The sound follows at the next block.
    pub fn set_param(&self, index: usize, norm: f32) {
        each!(self, x => x.set_param(index, norm))
    }

    /// How the plug-in writes parameter `index` at its position now.
    pub fn param_text(&self, index: usize) -> String {
        each!(self, x => x.param_text(index))
    }

    /// The plug-in's own delay in samples.
    pub fn latency_samples(&self) -> usize {
        each!(self, x => x.latency_samples())
    }

    /// Everything the plug-in wants in a project file, or `None` if it has no state to give.
    pub fn save_state(&self) -> Option<Vec<u8>> {
        each!(self, x => x.save_state())
    }

    /// Puts back a state made by [`Instance::save_state`]. Returns whether the plug-in took it.
    pub fn load_state(&self, state: &[u8]) -> bool {
        each!(self, x => x.load_state(state))
    }

    /// Call often on the main thread (once a frame): the plug-in's main-thread work, and the
    /// watch on a plug-in's process that stopped answering.
    pub fn idle(&self) {
        each!(self, x => x.idle())
    }

    /// The handle the audio thread plays.
    pub fn processor(&self) -> Processor {
        Processor(match &self.0 {
            Kind::Local(x) => ProcessorKind::Local(x.processor()),
            #[cfg(any(unix, windows))]
            Kind::Remote(x) => ProcessorKind::Remote(RemoteProcessor::new(x)),
        })
    }

    /// Whether the plug-in's process ended on its own (it crashed, or hung and was ended). The
    /// sound then passes through its slot unchanged. Never true for a plug-in loaded with
    /// [`load`](crate::load): a crash there ends Pro Wave.
    pub fn crashed(&self) -> bool {
        remote!(self, x => x.crashed(), false)
    }

    /// Whether the plug-in runs in a process that restricted itself (see
    /// [`restrict_this_process`](crate::restrict_this_process)). False for a plug-in in this
    /// process.
    pub fn restricted(&self) -> bool {
        remote!(self, x => x.restricted(), false)
    }

    /// Starts a crashed plug-in's process again, in the background, with `state` (what
    /// [`Instance::save_state`] gave before), unless it ended too often lately. The audio
    /// thread's handles keep working: they play the new process once it is up.
    pub fn revive(&self, state: Option<Vec<u8>>) -> Revival {
        remote!(self, x => x.revive(state), {
            let _ = state;
            Revival::NotNeeded
        })
    }

    /// Whether the plug-in has a side-chain input.
    pub fn has_side_chain(&self) -> bool {
        each!(self, x => x.has_side_chain())
    }

    /// The stereo output pairs an instrument has beyond its main one.
    pub fn extra_outputs(&self) -> usize {
        each!(self, x => x.extra_outputs())
    }

    /// Whether the plug-in's own window can be shown (it runs in a process of its own and the
    /// system has a window system).
    pub fn has_editor(&self) -> bool {
        remote!(self, x => x.has_editor(), false)
    }

    /// Shows the plug-in's own window, titled `title` (Logic: the channel strip's name), with
    /// the power button lit unless `bypassed`.
    pub fn open_editor(&self, title: &str, bypassed: bool) {
        remote!(self, x => x.open_editor(title, bypassed), {
            let _ = (title, bypassed);
        })
    }

    pub fn close_editor(&self) {
        remote!(self, x => x.close_editor(), ())
    }

    /// Whether the plug-in's own window is on screen.
    pub fn editor_open(&self) -> bool {
        remote!(self, x => x.editor_open(), false)
    }

    /// Whether the power button of the plug-in's own window was clicked since the last call
    /// (an odd number of times): the caller toggles Bypass.
    pub fn take_power_click(&self) -> bool {
        remote!(self, x => x.take_power_click(), false)
    }
}

impl Processor {
    /// One block in place. `left` and `right` must have the same length, at most the block
    /// size given at load. An instrument ignores the input. No allocation, no lock.
    pub fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        each_processor!(&mut self.0, p => p.process(left, right))
    }

    /// A MIDI message for the next block ([`MidiEvent::offset`] inside it). Messages are played
    /// in the order given; past [`MAX_EVENTS`](crate::MAX_EVENTS) in one block they are
    /// dropped. On the audio thread; no allocation, no lock.
    pub fn send_midi(&mut self, event: MidiEvent) {
        each_processor!(&mut self.0, p => p.send_midi(event))
    }

    /// Where the song is at the next block's first frame: its tempo, position, time signature,
    /// bar, cycle and whether it plays. Tempo-synced plug-ins follow it. On the audio thread,
    /// before [`Processor::process`]; no allocation, no lock.
    pub fn set_position(&mut self, pos: &SongPosition) {
        each_processor!(&mut self.0, p => p.set_position(pos))
    }

    /// Whether the plug-in has a side-chain input.
    pub fn has_side_chain(&self) -> bool {
        each_processor!(&self.0, p => p.has_side_chain())
    }

    /// The stereo output pairs an instrument has beyond its main one.
    pub fn extra_outputs(&self) -> usize {
        each_processor!(&self.0, p => p.extra_outputs())
    }

    /// Extra output pair `pair` (0 is outputs 3-4) of the last [`Processor::process`], on the
    /// audio thread; silence for a pair there is none of. No allocation, no lock.
    pub fn extra_output(&self, pair: usize, left: &mut [f32], right: &mut [f32]) {
        each_processor!(&self.0, p => p.extra_output(pair, left, right))
    }

    /// The side chain's signal (left, right) for the next [`Processor::process`], as long as
    /// its block. A plug-in without the input ignores it; one that is not given it hears
    /// silence there. On the audio thread; no allocation, no lock.
    pub fn set_side_chain(&mut self, left: &[f32], right: &[f32]) {
        each_processor!(&mut self.0, p => p.set_side_chain(left, right))
    }

    /// Automation, on the audio thread: parameter `index` goes to position `norm` at the start
    /// of the next block.
    pub fn set_param_norm(&mut self, index: usize, norm: f32) {
        self.set_param_at(0, index, norm);
    }

    /// Automation at a frame: parameter `index` goes to position `norm` at frame `offset` of
    /// the next block (one past the block's end: at its last frame). A plug-in of a format
    /// that cannot say when ([`Processor::sample_accurate`]) takes it at the block's start. On
    /// the audio thread; no allocation, no lock.
    pub fn set_param_at(&mut self, offset: u32, index: usize, norm: f32) {
        each_processor!(&mut self.0, p => p.set_param_at(offset, index, norm))
    }

    /// Whether the plug-in's format takes a parameter move at a frame inside a block: CLAP,
    /// VST3 and Audio Units do; an LV2 control port holds one value for a whole block.
    pub fn sample_accurate(&self) -> bool {
        each_processor!(&self.0, p => p.format() != Format::Lv2)
    }

    pub fn latency_samples(&self) -> usize {
        each_processor!(&self.0, p => p.latency_samples())
    }

    /// Clears the plug-in's memory (tails, filter state).
    pub fn reset(&mut self) {
        each_processor!(&mut self.0, p => p.reset())
    }

    /// Offline rendering (not in real time): a plug-in in its own process is waited for, block
    /// by block, instead of its late blocks passing dry. A plug-in in this process runs at the
    /// engine's own pace, so nothing changes for it.
    pub fn set_offline(&mut self, offline: bool) {
        match &mut self.0 {
            ProcessorKind::Local(_) => {
                let _ = offline;
            }
            #[cfg(any(unix, windows))]
            ProcessorKind::Remote(p) => p.set_offline(offline),
        }
    }
}
