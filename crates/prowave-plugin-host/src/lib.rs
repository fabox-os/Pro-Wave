//! Third-party plug-in hosting: CLAP, VST3 and (on macOS) Audio Units, as audio effects.
//!
//! Logic Pro hosts Audio Units in a channel strip's Audio FX slots and lists them in its
//! Plug-in Manager. This crate is that for Pro Wave: [`scan_file`] and [`scan_audio_units`] list
//! what is installed, [`load`] makes an [`Instance`] of one, and the instance's [`Processor`] is
//! what the audio thread runs, one block at a time.
//!
//! The three formats are C interfaces, written out here by hand (no SDK is linked): `clap.rs`,
//! `vst3.rs` and `au.rs`. Each is a `Backend`; the rest of the crate does not know which.
//!
//! A plug-in is native code, so every `unsafe` block here calls into it or reads what it
//! returned, and has a SAFETY comment. [`load`] runs the plug-in inside the calling process,
//! where a crash takes that process down. [`load_sandboxed`] gives it a process of its own
//! (`sandbox.rs`): the sound crosses in shared memory, and a plug-in that crashes or hangs
//! while playing leaves the sound passing through its slot. That process also shows the
//! plug-in's own window (`mac.rs`, or `x11.rs` on Linux). The app scans in a child process too
//! (`prowave --scan-plugin`), since a scan runs every plug-in once.
//!
//! Threads: an [`Instance`] belongs to the main (UI) thread, a [`Processor`] to the audio
//! thread. A parameter moved on the main thread travels to the audio thread through a lock-free
//! queue and reaches the plug-in at the start of the next block.
//!
//! **The song's position** (tempo, beat, time signature, bar, cycle, playing) goes to the plug-in
//! with every block ([`Processor::set_position`], see [`SongPosition`]): a CLAP plug-in gets a
//! transport event, a VST3 plug-in its `ProcessContext`, an Audio Unit its host callbacks.
//!
//! Not done: instruments (a plug-in must take and give audio), side-chain inputs (they get
//! silence), surround; the song position for LV2 plug-ins; a process of its own on Windows
//! ([`load_sandboxed`] loads in-process there); the plug-ins' own windows on Windows.
#![deny(clippy::unwrap_used, clippy::expect_used)]

use std::cell::UnsafeCell;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

/// The OS view handle a plug-in's own editor attaches to. The typed variants keep a Cocoa view
/// from being handed to a Linux plug-in, and vice versa.
#[derive(Clone, Copy, Debug)]
pub(crate) enum EditorParent {
    #[cfg(target_os = "macos")]
    Cocoa(*mut std::ffi::c_void),
    #[cfg(target_os = "linux")]
    X11 {
        // Kept for the typed X11 handle; neither editor format needs it in its attach call.
        _display: *mut std::ffi::c_void,
        window: u64,
    },
}

#[cfg(target_os = "macos")]
mod au;
mod bundled;
mod clap;
#[cfg(target_os = "linux")]
mod lv2;
#[cfg(target_pointer_width = "64")]
pub use clap::ExperimentalClapInstrument;
#[cfg(target_os = "macos")]
mod mac;
#[cfg(any(unix, all(windows, target_pointer_width = "64")))]
#[cfg_attr(windows, allow(dead_code))]
mod sandbox;
pub use bundled::{group as bundled_group, list as bundled_effects, nam_model, nam_state, NAM_ID};
#[cfg(all(any(unix, windows), target_pointer_width = "64"))]
pub use sandbox::instrument::SandboxedVst3Instrument;
/// Same isolated transport for CLAP and VST3 software instruments.
#[cfg(all(any(unix, windows), target_pointer_width = "64"))]
pub type SandboxedInstrument = SandboxedVst3Instrument;
mod song_position;
pub use song_position::SongPosition;
mod vst3;
#[cfg(target_pointer_width = "64")]
pub use vst3::{
    ExperimentalVst3Instrument, InstrumentBlockError, InstrumentControlEvent,
    InstrumentControlKind, InstrumentNoteEvent, InstrumentNoteKind, MAX_INSTRUMENT_CONTROLS,
    MAX_INSTRUMENT_EVENTS,
};

/// Exclusive local software instrument used by isolated child hosts and validation tools.
/// Both formats expose the same musical block, parameter and opaque state API.
#[cfg(target_pointer_width = "64")]
pub enum ExperimentalInstrument {
    Vst3(Box<ExperimentalVst3Instrument>),
    Clap(Box<ExperimentalClapInstrument>),
}
#[cfg(target_pointer_width = "64")]
impl ExperimentalInstrument {
    pub fn scan(format: crate::Format, path: &Path) -> Result<Vec<PluginInfo>, Error> {
        match format {
            crate::Format::Vst3 => ExperimentalVst3Instrument::scan(path),
            crate::Format::Clap => ExperimentalClapInstrument::scan(path),
            _ => Err(Error::Unsupported),
        }
    }
    pub fn load(info: &PluginInfo, rate: f64, block: usize) -> Result<Self, Error> {
        match info.format {
            crate::Format::Vst3 => ExperimentalVst3Instrument::load(info, rate, block)
                .map(Box::new)
                .map(Self::Vst3),
            crate::Format::Clap => ExperimentalClapInstrument::load(info, rate, block)
                .map(Box::new)
                .map(Self::Clap),
            _ => Err(Error::Unsupported),
        }
    }
    pub fn parameters(&self) -> Vec<ParamInfo> {
        match self {
            Self::Vst3(x) => x.parameters(),
            Self::Clap(x) => x.parameters(),
        }
    }
    pub fn parameter(&self, index: usize) -> f32 {
        match self {
            Self::Vst3(x) => x.parameter(index),
            Self::Clap(x) => x.parameter(index),
        }
    }
    pub fn latency_samples(&self) -> usize {
        match self {
            Self::Vst3(x) => x.latency_samples(),
            Self::Clap(x) => x.latency_samples(),
        }
    }
    pub fn save_state(&self) -> Option<Vec<u8>> {
        match self {
            Self::Vst3(x) => x.save_state(),
            Self::Clap(x) => x.save_state(),
        }
    }
    pub fn load_state(&mut self, state: &[u8]) -> bool {
        match self {
            Self::Vst3(x) => x.load_state(state),
            Self::Clap(x) => x.load_state(state),
        }
    }
    pub fn configure(&mut self, changes: &[(u32, f32)]) -> bool {
        match self {
            Self::Vst3(x) => x.configure(changes),
            Self::Clap(x) => x.configure(changes),
        }
    }
    pub fn process_with_controls(
        &mut self,
        l: &mut [f32],
        r: &mut [f32],
        notes: &[InstrumentNoteEvent],
        controls: &[InstrumentControlEvent],
        changes: &[(u32, f32)],
        pos: &SongPosition,
    ) -> Result<(), InstrumentBlockError> {
        match self {
            Self::Vst3(x) => x.process_with_controls(l, r, notes, controls, changes, pos),
            Self::Clap(x) => x.process_with_controls(l, r, notes, controls, changes, pos),
        }
    }
}

#[cfg(target_os = "linux")]
pub(crate) mod x11;

/// The most parameter moves handed to a plug-in in one block; later ones wait for the next.
const MAX_CHANGES: usize = 128;
/// The parameter moves that can wait between the main thread and the audio thread.
const QUEUE: usize = 1024;
/// The most parameters read from one plug-in.
pub const MAX_PARAMS: usize = 4096;

/// A plug-in format.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Format {
    Clap,
    Vst3,
    AudioUnit,
    /// An effect built into Pro Wave from C++ sources ([`bundled_effects`]).
    Bundled,
    Lv2,
}

impl Format {
    /// The name the Plug-in Manager shows.
    pub fn name(self) -> &'static str {
        match self {
            Format::Clap => "CLAP",
            Format::Vst3 => "VST3",
            Format::AudioUnit => "Audio Unit",
            Format::Bundled => "Built-in",
            Format::Lv2 => "LV2",
        }
    }

    /// The format for a name written by [`Format::name`].
    pub fn from_name(name: &str) -> Option<Format> {
        [
            Format::Clap,
            Format::Vst3,
            Format::AudioUnit,
            Format::Lv2,
            Format::Bundled,
        ]
        .into_iter()
        .find(|f| f.name() == name)
    }
}

/// One installed plug-in, as a scan found it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PluginInfo {
    pub format: Format,
    /// What names the plug-in inside its file: a CLAP id, a VST3 class id in hexadecimal, or an
    /// Audio Unit's `type:subtype:manufacturer` codes.
    pub id: String,
    pub name: String,
    pub vendor: String,
    /// The plug-in's file or bundle (empty for an Audio Unit, which the system finds).
    pub path: PathBuf,
}

/// One parameter of a loaded plug-in.
#[derive(Clone, Debug, PartialEq)]
pub struct ParamInfo {
    pub name: String,
    /// The default position along the range, 0..=1.
    pub default: f32,
}

/// Actual editing control supplied by an integrated (Guitarix/NAM) backend. External
/// plug-ins do not supply this metadata, so their native editors and controls are unchanged.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ControlStyle {
    Continuous,
    Stepped,
    Switch,
}

/// Real control range from the bundled effect, not inferred from its name.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BundledControl {
    pub style: ControlStyle,
    pub min: f32,
    pub max: f32,
    pub logarithmic: bool,
}

/// Why a plug-in could not be scanned or loaded.
#[derive(Debug)]
pub enum Error {
    /// The file is not there or is not a plug-in of its format.
    NotAPlugin(String),
    /// The plug-in refused a step of its start (the step is named).
    Refused(&'static str),
    /// The plug-in has no stereo or mono audio input and output (an instrument, a MIDI effect).
    NotAnEffect,
    /// The format does not exist on this system (an Audio Unit off macOS).
    Unsupported,
    /// The plug-in's own process did not start or did not answer (the reason is given).
    Process(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::NotAPlugin(why) => write!(f, "not a plug-in: {why}"),
            Error::Refused(step) => write!(f, "the plug-in refused to {step}"),
            Error::NotAnEffect => write!(f, "the plug-in is not an audio effect"),
            Error::Unsupported => write!(f, "this plug-in format is not available here"),
            Error::Process(why) => write!(f, "the plug-in's process failed: {why}"),
        }
    }
}

impl std::error::Error for Error {}

/// One format's side of a loaded plug-in. The `main_` methods are called on the main thread
/// only, `process` and `reset` on the audio thread only; the two may run at the same time, as
/// each format allows.
// The window methods are used where plug-in windows are hosted (macOS and Linux/X11).
#[cfg_attr(not(any(target_os = "macos", target_os = "linux")), allow(dead_code))]
pub(crate) trait Backend {
    fn params(&self) -> Vec<ParamInfo>;
    /// The position (0..=1) of parameter `index` now.
    fn main_param(&self, index: usize) -> f32;
    /// Tells the plug-in's main-thread side about a move (the audio side gets it in `process`).
    fn main_set_param(&self, _index: usize, _norm: f32) {}
    /// How the plug-in writes parameter `index` at position `norm` ("-3.0 dB").
    fn main_text(&self, index: usize, norm: f32) -> String;
    fn main_bundled_control(&self, _index: usize) -> Option<BundledControl> {
        None
    }
    fn main_bundled_canonical(&self, _index: usize, _norm: f32) -> Option<f32> {
        None
    }
    fn main_bundled_step(&self, _index: usize, _norm: f32, _step: i32) -> Option<f32> {
        None
    }
    fn main_latency(&self) -> usize;
    fn main_save(&self) -> Option<Vec<u8>>;
    fn main_load(&self, state: &[u8]) -> bool;
    /// Work the plug-in asked to do on the main thread.
    fn main_idle(&self) {}
    /// One block in place, after applying `changes` (parameter index, position), at song
    /// position `pos` (already made sensible, see [`SongPosition::sanitized`]).
    fn process(
        &self,
        left: &mut [f32],
        right: &mut [f32],
        changes: &[(u32, f32)],
        pos: &SongPosition,
    );
    fn reset(&self);
    /// Whether the plug-in has a window of its own.
    fn main_has_editor(&self) -> bool {
        false
    }
    /// Puts the plug-in's own view inside `parent` (an `NSView` on macOS, an X11 window id on
    /// Linux) and returns its size in the platform's units, or `None` if it refused.
    fn main_editor_open(&self, _parent: EditorParent) -> Option<(u32, u32)> {
        None
    }
    fn main_editor_close(&self) {}
    /// The size the plug-in asked its window to take since the last call, if it asked.
    fn main_editor_resized(&self) -> Option<(u32, u32)> {
        None
    }
}

/// What the audio thread keeps for one plug-in.
struct AudioSide {
    moves: rtrb::Consumer<(u32, f32)>,
    changes: [(u32, f32); MAX_CHANGES],
    /// Moves made on the audio thread itself (automation), waiting for the next block.
    pending: usize,
    /// Where the song is at the next block's first frame.
    position: SongPosition,
}

struct Shared {
    backend: Box<dyn Backend>,
    info: PluginInfo,
    params: Vec<ParamInfo>,
    /// The positions as the main thread last knew them.
    values: Mutex<Vec<f32>>,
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
    fn new(backend: Box<dyn Backend>, info: PluginInfo) -> Self {
        let params = backend.params();
        let values = (0..params.len()).map(|i| backend.main_param(i)).collect();
        let (tx, rx) = rtrb::RingBuffer::new(QUEUE);
        let latency = backend.main_latency();
        Self(Arc::new(Shared {
            backend,
            info,
            params,
            values: Mutex::new(values),
            to_audio: Mutex::new(tx),
            audio: UnsafeCell::new(AudioSide {
                moves: rx,
                changes: [(0, 0.0); MAX_CHANGES],
                pending: 0,
                position: SongPosition::default(),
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
            .and_then(|v| v.get(index).copied())
            .unwrap_or(0.0)
    }

    /// Moves parameter `index` to position `norm` (0..=1). The sound follows at the next block.
    pub fn set_param(&self, index: usize, norm: f32) {
        if index >= self.0.params.len() || !norm.is_finite() {
            return;
        }
        let norm = norm.clamp(0.0, 1.0);
        if let Ok(mut values) = self.0.values.lock() {
            values[index] = norm;
        }
        self.0.backend.main_set_param(index, norm);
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
                *v = self.0.backend.main_param(i);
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
    #[cfg_attr(not(unix), allow(dead_code))]
    pub(crate) fn refresh(&self, skip: impl Fn(usize) -> bool) -> Vec<(usize, f32)> {
        let mut moved = Vec::new();
        if let Ok(mut values) = self.0.values.lock() {
            for (i, known) in values.iter_mut().enumerate() {
                if skip(i) {
                    continue;
                }
                let now = self.0.backend.main_param(i);
                if (now - *known).abs() > 1e-6 {
                    *known = now;
                    moved.push((i, now));
                }
            }
        }
        moved
    }

    #[cfg_attr(not(unix), allow(dead_code))]
    pub(crate) fn backend(&self) -> &dyn Backend {
        &*self.0.backend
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
        let mut n = audio.pending;
        while n < MAX_CHANGES {
            match audio.moves.pop() {
                Ok(change) => {
                    audio.changes[n] = change;
                    n += 1;
                }
                Err(_) => break,
            }
        }
        audio.pending = 0;
        let frames = left.len().min(right.len());
        // SAFETY: `shared` points into the `Arc` this handle holds.
        let backend = unsafe { &(*shared).backend };
        backend.process(
            &mut left[..frames],
            &mut right[..frames],
            &audio.changes[..n],
            &audio.position,
        );
    }

    /// Where the song is at the next block's first frame (see [`SongPosition`]).
    pub fn set_position(&mut self, pos: &SongPosition) {
        self.audio().position = pos.sanitized();
    }

    /// Automation, on the audio thread: parameter `index` goes to position `norm` at the next
    /// block.
    pub fn set_param_norm(&mut self, index: usize, norm: f32) {
        if index >= self.0.params.len() || !norm.is_finite() {
            return;
        }
        let audio = self.audio();
        if audio.pending < MAX_CHANGES {
            audio.changes[audio.pending] = (index as u32, norm.clamp(0.0, 1.0));
            audio.pending += 1;
        }
    }

    pub fn latency_samples(&self) -> usize {
        self.0.latency.load(Ordering::Relaxed)
    }

    /// Clears the plug-in's memory (tails, filter state).
    pub fn reset(&mut self) {
        self.0.backend.reset();
    }
}

#[derive(Clone)]
enum Kind {
    Local(LocalInstance),
    #[cfg(unix)]
    Remote(Arc<sandbox::Remote>),
}

/// A loaded plug-in, for the main thread: its parameters, its state, its latency, its window.
/// It runs inside Pro Wave ([`load`]) or in a process of its own ([`load_sandboxed`]).
#[derive(Clone)]
pub struct Instance(Kind);

enum ProcessorKind {
    Local(LocalProcessor),
    #[cfg(unix)]
    Remote(sandbox::RemoteProcessor),
}

/// A loaded plug-in, for the audio thread. Cloning gives another handle on the same plug-in;
/// only one may be played at a time.
pub struct Processor(ProcessorKind);

impl Clone for Processor {
    fn clone(&self) -> Self {
        Processor(match &self.0 {
            ProcessorKind::Local(p) => ProcessorKind::Local(p.clone()),
            #[cfg(unix)]
            ProcessorKind::Remote(p) => ProcessorKind::Remote(p.clone()),
        })
    }
}

macro_rules! each {
    ($self:expr, $x:ident => $body:expr) => {
        match &$self.0 {
            Kind::Local($x) => $body,
            #[cfg(unix)]
            Kind::Remote($x) => $body,
        }
    };
}

impl Instance {
    #[cfg_attr(not(unix), allow(dead_code))]
    pub(crate) fn local(&self) -> Option<&LocalInstance> {
        match &self.0 {
            Kind::Local(local) => Some(local),
            #[cfg(unix)]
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

    /// Bundled-only editing metadata; intentionally does not alter the external-host protocol.
    pub fn bundled_control(&self, index: usize) -> Option<BundledControl> {
        if self.info().format != Format::Bundled {
            return None;
        }
        self.local()?.0.backend.main_bundled_control(index)
    }

    /// The real integrated effect's wording for a position, without changing its state. This
    /// allows a displayed automation lane to show exactly the value that is playing.
    pub fn bundled_text_at(&self, index: usize, norm: f32) -> Option<String> {
        self.bundled_control(index)?;
        if !norm.is_finite() {
            return None;
        }
        Some(
            self.local()?
                .0
                .backend
                .main_text(index, norm.clamp(0.0, 1.0)),
        )
    }

    /// Snap a switch or selector to its actual control position using its own mapping.
    pub fn bundled_canonical(&self, index: usize, norm: f32) -> Option<f32> {
        if self.info().format != Format::Bundled || !norm.is_finite() {
            return None;
        }
        self.local()?
            .0
            .backend
            .main_bundled_canonical(index, norm.clamp(0.0, 1.0))
    }

    /// Move a stepped control exactly one real increment; its backend knows the range/mapping.
    pub fn bundled_step(&self, index: usize, norm: f32, step: i32) -> Option<f32> {
        if self.info().format != Format::Bundled || !norm.is_finite() {
            return None;
        }
        self.local()?
            .0
            .backend
            .main_bundled_step(index, norm.clamp(0.0, 1.0), step)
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

    /// Call often on the main thread (once a frame): the plug-in's main-thread work.
    pub fn idle(&self) {
        each!(self, x => x.idle())
    }

    /// The handle the audio thread plays.
    pub fn processor(&self) -> Processor {
        Processor(match &self.0 {
            Kind::Local(x) => ProcessorKind::Local(x.processor()),
            #[cfg(unix)]
            Kind::Remote(x) => ProcessorKind::Remote(sandbox::RemoteProcessor::new(x)),
        })
    }

    /// Whether the plug-in's process ended on its own (it crashed). The sound then passes
    /// through its slot unchanged. Never true for a plug-in loaded with [`load`]: a crash
    /// there ends Pro Wave.
    pub fn crashed(&self) -> bool {
        match &self.0 {
            Kind::Local(_) => false,
            #[cfg(unix)]
            Kind::Remote(x) => x.crashed(),
        }
    }

    /// Whether the plug-in's own window can be shown (macOS or Linux/X11, in a process of its
    /// own).
    pub fn has_editor(&self) -> bool {
        match &self.0 {
            Kind::Local(_) => false,
            #[cfg(unix)]
            Kind::Remote(x) => x.has_editor(),
        }
    }

    /// Shows the plug-in's own window, titled `title` (Logic: the channel strip's name), with
    /// the power button lit unless `bypassed`.
    pub fn open_editor(&self, title: &str, bypassed: bool) {
        match &self.0 {
            Kind::Local(_) => {}
            #[cfg(unix)]
            Kind::Remote(x) => x.open_editor(title, bypassed),
        }
        let _ = (title, bypassed);
    }

    pub fn close_editor(&self) {
        match &self.0 {
            Kind::Local(_) => {}
            #[cfg(unix)]
            Kind::Remote(x) => x.close_editor(),
        }
    }

    /// Whether the plug-in's own window is on screen.
    pub fn editor_open(&self) -> bool {
        match &self.0 {
            Kind::Local(_) => false,
            #[cfg(unix)]
            Kind::Remote(x) => x.editor_open(),
        }
    }

    /// Whether the power button of the plug-in's own window was clicked since the last call
    /// (an odd number of times): the caller toggles Bypass.
    pub fn take_power_click(&self) -> bool {
        match &self.0 {
            Kind::Local(_) => false,
            #[cfg(unix)]
            Kind::Remote(x) => x.take_power_click(),
        }
    }
}

impl Processor {
    /// One block in place. `left` and `right` must have the same length, at most the block
    /// size given at load. No allocation, no lock.
    pub fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        match &mut self.0 {
            ProcessorKind::Local(p) => p.process(left, right),
            #[cfg(unix)]
            ProcessorKind::Remote(p) => p.process(left, right),
        }
    }

    /// Where the song is at the next block's first frame: its tempo, position, time signature,
    /// bar, cycle and whether it plays. Tempo-synced plug-ins follow it. On the audio thread,
    /// before [`Processor::process`]; no allocation, no lock.
    pub fn set_position(&mut self, pos: &SongPosition) {
        match &mut self.0 {
            ProcessorKind::Local(p) => p.set_position(pos),
            #[cfg(unix)]
            ProcessorKind::Remote(p) => p.set_position(pos),
        }
    }

    /// Automation, on the audio thread: parameter `index` goes to position `norm` at the next
    /// block.
    pub fn set_param_norm(&mut self, index: usize, norm: f32) {
        match &mut self.0 {
            ProcessorKind::Local(p) => p.set_param_norm(index, norm),
            #[cfg(unix)]
            ProcessorKind::Remote(p) => p.set_param_norm(index, norm),
        }
    }

    pub fn latency_samples(&self) -> usize {
        match &self.0 {
            ProcessorKind::Local(p) => p.latency_samples(),
            #[cfg(unix)]
            ProcessorKind::Remote(p) => p.latency_samples(),
        }
    }

    /// Clears the plug-in's memory (tails, filter state).
    pub fn reset(&mut self) {
        match &mut self.0 {
            ProcessorKind::Local(p) => p.reset(),
            #[cfg(unix)]
            ProcessorKind::Remote(p) => p.reset(),
        }
    }

    /// Offline rendering (not in real time): a plug-in in its own process is waited for, block
    /// by block, instead of its late blocks passing dry. A plug-in in this process runs at the
    /// engine's own pace, so nothing changes for it.
    pub fn set_offline(&mut self, offline: bool) {
        // Only a process-isolated plug-in (Unix) has anything to wait for.
        #[cfg(not(unix))]
        let _ = offline;
        match &mut self.0 {
            ProcessorKind::Local(_) => {}
            #[cfg(unix)]
            ProcessorKind::Remote(p) => p.set_offline(offline),
        }
    }
}

<<<<<<< HEAD
=======
/// `<config folder>/prowave`: %APPDATA% on Windows, ~/Library/Application Support on macOS,
/// $XDG_CONFIG_HOME or ~/.config elsewhere. `None` when no home folder is known.
fn config_dir() -> Option<PathBuf> {
    let var = |name: &str| {
        std::env::var_os(name)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    let base = if cfg!(windows) {
        var("APPDATA")?
    } else if cfg!(target_os = "macos") {
        var("HOME")?.join("Library").join("Application Support")
    } else {
        var("XDG_CONFIG_HOME").or_else(|| var("HOME").map(|h| h.join(".config")))?
    };
    Some(base.join("prowave"))
}

>>>>>>> 9d25870 (perf: optimize VST scan and add user folder config)
/// The folders plug-ins of `format` are installed in on this system (existing or not).
pub fn folders(format: Format) -> Vec<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let under_home = |rest: &str| home.as_ref().map(|h| h.join(rest));
    let (dir, env) = match format {
        Format::Clap => ("CLAP", "CLAP_PATH"),
        Format::Vst3 => ("VST3", "VST3_PATH"),
        Format::AudioUnit | Format::Bundled => return Vec::new(),
        Format::Lv2 => {
            // LV2 bundles live in standard system paths; env LV2_PATH overrides.
            let mut out: Vec<PathBuf> = std::env::var_os("LV2_PATH")
                .map(|v| std::env::split_paths(&v).collect())
                .unwrap_or_default();
            out.push(PathBuf::from("/usr/lib/lv2"));
            out.push(PathBuf::from("/usr/local/lib/lv2"));
            if let Some(h) = home.as_ref() {
                out.push(h.join(".lv2"));
            }
            return out;
        }
    };
    let mut out: Vec<PathBuf> = std::env::var_os(env)
        .map(|v| std::env::split_paths(&v).collect())
        .unwrap_or_default();
    if cfg!(target_os = "macos") {
        out.push(PathBuf::from(format!("/Library/Audio/Plug-Ins/{dir}")));
        out.extend(under_home(&format!("Library/Audio/Plug-Ins/{dir}")));
    } else if cfg!(windows) {
        for var in ["COMMONPROGRAMFILES", "LOCALAPPDATA"] {
            if let Some(base) = std::env::var_os(var) {
                let base = PathBuf::from(base);
                out.push(if var == "LOCALAPPDATA" {
                    base.join("Programs").join("Common").join(dir)
                } else {
                    base.join(dir)
                });
            }
        }
    } else {
        let lower = dir.to_ascii_lowercase();
        out.extend(under_home(&format!(".{lower}")));
        out.push(PathBuf::from(format!("/usr/lib/{lower}")));
        out.push(PathBuf::from(format!("/usr/local/lib/{lower}")));
    }
<<<<<<< HEAD
=======
    // User custom folders from vst_paths.txt (same config dir as recent.txt)
    if let Some(config_dir) = config_dir() {
        let file = config_dir.join("vst_paths.txt");
        if let Ok(text) = std::fs::read_to_string(file) {
            for line in text.lines() {
                let line = line.trim();
                if !line.is_empty() {
                    out.push(PathBuf::from(line));
                }
            }
        }
    }
>>>>>>> 9d25870 (perf: optimize VST scan and add user folder config)
    out
}

/// The plug-in files and bundles of `format` under [`folders`], sorted.
pub fn installed(format: Format) -> Vec<PathBuf> {
    let ext = match format {
        Format::Clap => "clap",
        Format::Vst3 => "vst3",
        Format::AudioUnit | Format::Bundled => return Vec::new(),
        Format::Lv2 => "lv2",
    };
    installed_under(folders(format), ext)
}

fn installed_under(roots: Vec<PathBuf>, ext: &str) -> Vec<PathBuf> {
    use std::collections::HashSet;
    // Vendor folders may be nested or symlinked. Bound the depth and remember visited
    // directories to avoid following a symlink cycle; never descend into a plug-in bundle.
    fn walk(
        path: &Path,
        ext: &str,
        depth: usize,
        seen: &mut HashSet<PathBuf>,
        out: &mut Vec<PathBuf>,
    ) {
<<<<<<< HEAD
=======
        // Fast check: does this path end with the extension? (bundle or file)
>>>>>>> 9d25870 (perf: optimize VST scan and add user folder config)
        if path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case(ext))
        {
            if path.is_file() || path.is_dir() {
                let canonical = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
                if seen.insert(canonical) {
                    out.push(path.to_path_buf());
                }
            }
            return;
        }
        if depth == 0 || !path.is_dir() {
            return;
        }
        // Canonicalize and record each directory before descending to detect symlink cycles
        // at every depth. This still follows symlinked vendor folders but prevents infinite
        // traversal if a link points back to an ancestor.
        if let Ok(canonical) = path.canonicalize() {
            if !seen.insert(canonical) {
                return;
            }
        }
        // Read directory once, collect and sort entries, then check for plugin dirs
        // and recurse in a single pass to avoid double enumeration.
        let mut paths: Vec<_> = match std::fs::read_dir(path) {
            Ok(entries) => entries.flatten().map(|entry| entry.path()).collect(),
            Err(_) => return,
        };
        paths.sort();

        // Quick pre-check: if this directory has no subdirectories that could contain plugins,
        // skip recursion entirely.
        let has_plugin_dirs = paths.iter().any(|p| {
            p.is_dir()
                || p.extension()
                    .and_then(|x| x.to_str())
                    .is_some_and(|x| x.eq_ignore_ascii_case(ext))
        });
        if !has_plugin_dirs {
            return;
        }

        for entry in paths {
            let mut paths: Vec<_> = entries.flatten().map(|entry| entry.path()).collect();
            paths.sort();
            for entry in paths {
                walk(&entry, ext, depth - 1, seen, out);
            }
        }
    }
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    // Depth 12 preserves previous supported nesting (vendor/.../name.vst3 up to 12 levels).
    // The previous code used 12; reducing it would omit plug-ins in deeper folder layouts.
    for root in roots.into_iter().filter(|p| !p.as_os_str().is_empty()) {
        walk(&root, ext, 12, &mut seen, &mut out);
    }
    out.sort();
    out.dedup();
    out
}

/// Fingerprint of the actual library file and bundle for the plug-in scan cache. Updating
/// a binary in-place need not change its parent directory's modification time.
pub fn file_stamp(format: Format, path: &Path) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hash = std::collections::hash_map::DefaultHasher::new();
    let library = match format {
        Format::Clap => Some(clap::library_file(path)),
        Format::Vst3 => vst3::library_file(path),
        Format::AudioUnit | Format::Bundled | Format::Lv2 => None,
    };
    // An LV2 bundle is a folder of its libraries and descriptions, any of which may change.
    let mut inside: Vec<PathBuf> = if format == Format::Lv2 {
        std::fs::read_dir(path)
            .map(|dir| dir.flatten().map(|e| e.path()).collect())
            .unwrap_or_default()
    } else {
        Vec::new()
    };
    inside.sort();
    for entry in [Some(path.to_path_buf()), library]
        .into_iter()
        .flatten()
        .chain(inside)
    {
        if let Ok(meta) = std::fs::metadata(&entry) {
            entry.hash(&mut hash);
            meta.len().hash(&mut hash);
            meta.modified().ok().hash(&mut hash);
        }
    }
    hash.finish()
}

/// The audio effects inside one CLAP or VST3 file. This loads the file and runs its code.
pub fn scan_file(format: Format, path: &Path) -> Result<Vec<PluginInfo>, Error> {
    match format {
        Format::Clap => clap::scan(path),
        Format::Vst3 => vst3::scan(path),
        Format::AudioUnit | Format::Bundled => Err(Error::Unsupported),
        #[cfg(target_os = "linux")]
        Format::Lv2 => lv2::scan(path),
        #[cfg(not(target_os = "linux"))]
        Format::Lv2 => Err(Error::Unsupported),
    }
}

/// The Audio Unit effects the system knows (none off macOS). This runs no plug-in code.
pub fn scan_audio_units() -> Vec<PluginInfo> {
    #[cfg(target_os = "macos")]
    {
        au::scan()
    }
    #[cfg(not(target_os = "macos"))]
    {
        Vec::new()
    }
}

/// Loads `info` to play stereo sound at `sample_rate` in blocks of at most `max_block` samples.
/// Call on the main thread.
pub fn load(info: &PluginInfo, sample_rate: f64, max_block: usize) -> Result<Instance, Error> {
    let block = max_block.clamp(1, 8192);
    let rate = if sample_rate.is_finite() {
        sample_rate.clamp(8_000.0, 384_000.0)
    } else {
        48_000.0
    };
    let backend: Box<dyn Backend> = match info.format {
        Format::Clap => Box::new(clap::load(&info.path, &info.id, rate, block)?),
        Format::Vst3 => Box::new(vst3::load(&info.path, &info.id, rate, block)?),
        Format::Bundled => Box::new(bundled::load(&info.id, rate, block)?),
        #[cfg(target_os = "macos")]
        Format::AudioUnit => Box::new(au::load(&info.id, rate, block)?),
        #[cfg(not(target_os = "macos"))]
        Format::AudioUnit => return Err(Error::Unsupported),
        #[cfg(target_os = "linux")]
        Format::Lv2 => Box::new(lv2::load(&info.path, &info.id, rate, block)?),
        #[cfg(not(target_os = "linux"))]
        Format::Lv2 => return Err(Error::Unsupported),
    };
    Ok(Instance(Kind::Local(LocalInstance::new(
        backend,
        info.clone(),
    ))))
}

/// The command-line flag of a plug-in's own process: `<program> --plugin-host <arguments>`.
pub const HOST_ARG: &str = "--plugin-host";

/// Loads `info` in a process of its own, started from `program` (the app itself, or any program
/// that calls [`serve_if_requested`] first thing). The plug-in's sound crosses in shared memory;
/// if the plug-in crashes or hangs, its slot passes the sound through and Pro Wave goes on.
/// Where a process of its own is not available (Windows, for now) this is [`load`].
pub fn load_sandboxed(
    info: &PluginInfo,
    sample_rate: f64,
    max_block: usize,
    program: &Path,
) -> Result<Instance, Error> {
    // Built-in effects are part of the program: nothing to isolate.
    if info.format == Format::Bundled {
        return load(info, sample_rate, max_block);
    }
    #[cfg(unix)]
    {
        let block = max_block.clamp(1, sandbox::MAX_BLOCK);
        sandbox::Remote::start(info, sample_rate, block, program)
            .map(|remote| Instance(Kind::Remote(remote)))
    }
    #[cfg(not(unix))]
    {
        let _ = program;
        load(info, sample_rate, max_block)
    }
}

/// When the arguments are those of a plug-in's own process ([`HOST_ARG`]), runs it and never
/// returns; otherwise returns at once. A program passed to [`load_sandboxed`] calls this first.
pub fn serve_if_requested(args: &[std::ffi::OsString]) {
    #[cfg(any(unix, all(windows, target_pointer_width = "64")))]
    if let Some(at) = args.iter().position(|a| a == HOST_ARG) {
        #[cfg(windows)]
        if args.get(at + 9).is_none_or(|a| a != "instrument") {
            return;
        }
        sandbox::serve(&args[at + 1..]);
    }
    let _ = args;
}

/// The program inside a macOS bundle (`Contents/MacOS/<name>`): the one `Info.plist` names,
/// else the one named like the bundle, else the only file there.
pub(crate) fn bundle_binary(bundle: &Path) -> Option<PathBuf> {
    let dir = bundle.join("Contents").join("MacOS");
    let named = std::fs::read_to_string(bundle.join("Contents").join("Info.plist"))
        .ok()
        .and_then(|plist| {
            let rest = plist.split("<key>CFBundleExecutable</key>").nth(1)?;
            let value = rest.split("<string>").nth(1)?.split("</string>").next()?;
            Some(dir.join(value.trim()))
        })
        .filter(|p| p.is_file());
    let by_stem = bundle
        .file_stem()
        .map(|s| dir.join(s))
        .filter(|p| p.is_file());
    named.or(by_stem).or_else(|| {
        let mut files = std::fs::read_dir(&dir).ok()?.flatten().map(|e| e.path());
        let first = files.next()?;
        files.next().is_none().then_some(first)
    })
}

/// A C string from a plug-in as text (empty for null).
///
/// # Safety
/// `ptr` is null or points to a NUL-terminated string that lives for the call.
pub(crate) unsafe fn c_text(ptr: *const std::os::raw::c_char) -> String {
    if ptr.is_null() {
        return String::new();
    }
    // SAFETY: the caller's contract.
    unsafe { std::ffi::CStr::from_ptr(ptr) }
        .to_string_lossy()
        .trim()
        .to_string()
}

/// The text in a fixed C buffer, up to its first NUL.
pub(crate) fn buffer_text(bytes: &[u8]) -> String {
    let end = bytes.iter().position(|b| *b == 0).unwrap_or(bytes.len());
    String::from_utf8_lossy(&bytes[..end]).trim().to_string()
}

#[cfg(test)]
mod discovery_tests {
    use super::*;

    #[test]
    fn nested_vendor_folders_and_explicit_bundle_paths_are_discovered_once() -> std::io::Result<()>
    {
        let root = std::env::temp_dir().join(format!("prowave-discovery-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let vendor = root.join("Vendor/Series/Effects/Collection");
        let bundle = vendor.join("MyPlugin.VST3");
        std::fs::create_dir_all(bundle.join("Contents/other.vst3"))?;
        let file = vendor.join("another.vst3");
        std::fs::write(&file, b"fixture")?;
        std::fs::write(vendor.join("unrelated.clap"), b"fixture")?;
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&root, vendor.join("cycle"))?;
            std::os::unix::fs::symlink(&file, vendor.join("zAlias.vst3"))?;
        }
        let mut expected = vec![bundle.clone(), file.clone()];
        expected.sort();
        assert_eq!(
            installed_under(vec![root.clone(), bundle.clone(), file.clone()], "vst3"),
            expected
        );
        assert_eq!(installed_under(vec![bundle.clone()], "vst3"), vec![bundle]);
        assert_eq!(installed_under(vec![file.clone()], "vst3"), vec![file]);
        std::fs::remove_dir_all(root)?;
        Ok(())
    }
}
