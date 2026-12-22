//! Third-party plug-in hosting: CLAP, VST3, (on macOS) Audio Units and (on Linux) LV2, as audio
//! effects and, except LV2, as instruments.
//!
//! Logic Pro hosts Audio Units in a channel strip's Audio FX and Instrument slots and lists them
//! in its Plug-in Manager. This crate is that for Pro Wave: [`scan_in_child`] and
//! [`scan_audio_units`] list what is installed, [`load`] makes an [`Instance`] of one, and the
//! instance's [`Processor`] is what the audio thread runs, one block at a time. An instrument
//! takes its notes through [`Processor::send_midi`].
//!
//! The formats are C interfaces, written out here by hand (no SDK is linked): `clap.rs`,
//! `vst3.rs`, `au.rs` and `lv2.rs`. Each is a `Backend`; the rest of the crate does not know
//! which.
//!
//! A plug-in is native code, so every `unsafe` block here calls into it or reads what it
//! returned, and has a SAFETY comment. [`load`] runs the plug-in inside the calling process,
//! where a crash takes that process down. [`load_sandboxed`] gives it a process of its own
//! (`sandbox/`): the sound crosses in shared memory, a plug-in that crashes or hangs while
//! playing leaves its slot passing the sound, and [`Instance::revive`] starts it again. That
//! process may not start programs (`sandbox/restrict.rs`), and it shows the
//! plug-in's own window (`mac.rs`, `x11.rs` on Linux, `win32.rs` on Windows). Listing what is
//! installed runs plug-in code too, so it happens in a child process with a time limit
//! (`scan.rs`).
//!
//! Threads: an [`Instance`] belongs to the main (UI) thread, a [`Processor`] to the audio
//! thread. A parameter moved on the main thread travels to the audio thread through a lock-free
//! queue and reaches the plug-in at the start of the next block.
//!
//! **The song's position** (tempo, beat, time signature, bar, cycle, playing) goes to the plug-in
//! with every block ([`Processor::set_position`], see [`SongPosition`]): a CLAP plug-in gets a
//! transport event, a VST3 plug-in its `ProcessContext`, an Audio Unit its host callbacks.
//!
//! **Side chain**: an effect with a second input (CLAP, VST3) hears what
//! [`Processor::set_side_chain`] gives it.
//!
//! **Several outputs**: an instrument's further stereo ports (CLAP, VST3) are read with
//! [`Processor::extra_output`] after each block. **Per-note expression** arrives as MPE's
//! member channels and reaches a CLAP plug-in as note expressions (`clap_expression.rs`).
//!
//! Not done: side chains and further outputs of Audio Units and LV2 plug-ins (their extra
//! inputs get silence), surround, VST3 note expression; LV2 instruments and the song position
//! for LV2 plug-ins.
#![deny(clippy::unwrap_used, clippy::expect_used)]
// A browser can load no plug-in, so what follows a load is dead code there.
#![cfg_attr(target_arch = "wasm32", allow(unused, unreachable_code))]

use std::path::{Path, PathBuf};

// `prowave_wasm::dl` stands in for `libloading` there.
#[cfg(not(target_arch = "wasm32"))]
use libloading as dl;
#[cfg(target_arch = "wasm32")]
use prowave_wasm::dl;

#[cfg(target_os = "macos")]
mod au;
mod changes;
mod clap;
mod clap_events;
mod clap_expression;
mod folders;
mod handle;
mod local;
#[cfg(target_os = "linux")]
mod lv2;
#[cfg(target_os = "macos")]
mod mac;
mod midi;
mod outputs;
mod sandbox;
mod scan;
mod side;
mod song_position;
mod vst3;
mod vst3_changes;
mod vst3_events;
#[cfg(windows)]
mod win32;
#[cfg(target_os = "linux")]
pub(crate) mod x11;

pub use folders::{folders, installed};
pub use handle::{Instance, Processor, Revival};
pub use midi::{MidiEvent, MAX_EVENTS};
pub use outputs::MAX_EXTRA_OUTPUTS;
pub use sandbox::restrict_this_process;
pub use scan::{
    info_line, parse_info_line, scan_audio_units, scan_file, scan_in_child,
    serve_scan_if_requested, ScanOutcome, SCAN_ARG,
};
pub use song_position::SongPosition;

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
    /// A Win32 `HWND`.
    #[cfg(windows)]
    Win32(*mut std::ffi::c_void),
}

/// The most parameter moves handed to a plug-in in one block; later ones wait for the next.
const MAX_CHANGES: usize = 128;
/// The parameter moves that can wait between the main thread and the audio thread.
const QUEUE: usize = 1024;
/// Puts a block's side chain into the two buffers a plug-in's side input reads: silence when
/// nothing feeds it, and for a `mono` input the middle of the two.
pub(crate) fn fill_side(
    into: &mut [Vec<f32>; 2],
    side: Option<[&[f32]; 2]>,
    mono: bool,
    frames: usize,
) {
    let [left, right] = into;
    let (left, right) = (&mut left[..frames], &mut right[..frames]);
    match side {
        Some([l, r]) if mono => {
            for ((out, l), r) in left.iter_mut().zip(l).zip(r) {
                *out = 0.5 * (l + r);
            }
        }
        Some([l, r]) => {
            left.copy_from_slice(&l[..frames]);
            right.copy_from_slice(&r[..frames]);
        }
        None => {
            left.fill(0.0);
            right.fill(0.0);
        }
    }
}

/// The most parameters read from one plug-in.
pub const MAX_PARAMS: usize = 4096;

/// A plug-in format.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Format {
    Clap,
    Vst3,
    AudioUnit,
    Lv2,
}

impl Format {
    /// The name the Plug-in Manager shows.
    pub fn name(self) -> &'static str {
        match self {
            Format::Clap => "CLAP",
            Format::Vst3 => "VST3",
            Format::AudioUnit => "Audio Unit",
            Format::Lv2 => "LV2",
        }
    }

    /// The format for a name written by [`Format::name`].
    pub fn from_name(name: &str) -> Option<Format> {
        [Format::Clap, Format::Vst3, Format::AudioUnit, Format::Lv2]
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
    /// Whether it is an instrument (it plays notes) rather than an audio effect.
    pub instrument: bool,
}

/// One parameter of a loaded plug-in.
#[derive(Clone, Debug, PartialEq)]
pub struct ParamInfo {
    pub name: String,
    /// The default position along the range, 0..=1.
    pub default: f32,
}

/// Why a plug-in could not be scanned or loaded.
#[derive(Debug)]
pub enum Error {
    /// The file is not there or is not a plug-in of its format.
    NotAPlugin(String),
    /// The plug-in refused a step of its start (the step is named).
    Refused(&'static str),
    /// The plug-in has no stereo or mono audio input and output (a MIDI effect), or an
    /// instrument has no stereo or mono output.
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
            Error::NotAnEffect => write!(f, "the plug-in has no usable audio ports"),
            Error::Unsupported => write!(f, "this plug-in format is not available here"),
            Error::Process(why) => write!(f, "the plug-in's process failed: {why}"),
        }
    }
}

impl std::error::Error for Error {}

/// What a block brings a plug-in beside the sound it processes.
pub(crate) struct Block<'a> {
    /// Parameter moves, in time order, inside the block.
    pub changes: &'a [changes::Change],
    /// Notes and controllers, in time order, inside the block (instruments only).
    pub events: &'a [MidiEvent],
    /// Where the song is (already made sensible, see [`SongPosition::sanitized`]).
    pub pos: &'a SongPosition,
    /// The side chain's signal, left and right, as long as the block, when one feeds it.
    pub side: Option<[&'a [f32]; 2]>,
}

/// One format's side of a loaded plug-in. The `main_` methods are called on the main thread
/// only, `process` and `reset` on the audio thread only; the two may run at the same time, as
/// each format allows.
pub(crate) trait Backend {
    fn params(&self) -> Vec<ParamInfo>;
    /// The position (0..=1) of parameter `index` now.
    fn main_param(&self, index: usize) -> f32;
    /// Tells the plug-in's main-thread side about a move (the audio side gets it in `process`).
    fn main_set_param(&self, _index: usize, _norm: f32) {}
    /// How the plug-in writes parameter `index` at position `norm` ("-3.0 dB").
    fn main_text(&self, index: usize, norm: f32) -> String;
    fn main_latency(&self) -> usize;
    fn main_save(&self) -> Option<Vec<u8>>;
    fn main_load(&self, state: &[u8]) -> bool;
    /// Work the plug-in asked to do on the main thread.
    fn main_idle(&self) {}
    /// Whether the plug-in has a side-chain input.
    fn main_has_side_chain(&self) -> bool {
        false
    }
    /// The stereo output pairs an instrument has beyond its main one (up to
    /// [`MAX_EXTRA_OUTPUTS`]).
    fn main_extra_outputs(&self) -> usize {
        0
    }
    /// What extra pair `pair` got in the last block, on the audio thread.
    fn extra_output(&self, _pair: usize, left: &mut [f32], right: &mut [f32]) {
        left.fill(0.0);
        right.fill(0.0);
    }
    /// One block in place, with what `block` brings. A format that can takes each parameter
    /// move at its frame. An instrument's input is silence; it writes its sound.
    fn process(&self, left: &mut [f32], right: &mut [f32], block: &Block);
    fn reset(&self);
    /// Whether the plug-in has a window of its own.
    fn main_has_editor(&self) -> bool {
        false
    }
    /// Puts the plug-in's own view inside `parent` (an `NSView` on macOS, an X11 window id on
    /// Linux, an `HWND` on Windows) and returns its size in the platform's units, or `None` if
    /// it refused.
    fn main_editor_open(&self, _parent: EditorParent) -> Option<(u32, u32)> {
        None
    }
    fn main_editor_close(&self) {}
    /// The size the plug-in asked its window to take since the last call, if it asked.
    fn main_editor_resized(&self) -> Option<(u32, u32)> {
        None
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
        Format::Clap => Box::new(clap::load(info, rate, block)?),
        Format::Vst3 => Box::new(vst3::load(info, rate, block)?),
        #[cfg(target_os = "macos")]
        Format::AudioUnit => Box::new(au::load(info, rate, block)?),
        #[cfg(not(target_os = "macos"))]
        Format::AudioUnit => return Err(Error::Unsupported),
        #[cfg(target_os = "linux")]
        Format::Lv2 => Box::new(lv2::load(&info.path, &info.id, rate, block)?),
        #[cfg(not(target_os = "linux"))]
        Format::Lv2 => return Err(Error::Unsupported),
    };
    Ok(Instance::local_new(backend, info.clone()))
}

/// The command-line flag of a plug-in's own process: `<program> --plugin-host <arguments>`.
pub const HOST_ARG: &str = "--plugin-host";

/// Loads `info` in a process of its own, started from `program` (the app itself, or any program
/// that calls [`serve_if_requested`] first thing). The plug-in's sound crosses in shared memory;
/// if the plug-in crashes or hangs, its slot passes the sound through and Pro Wave goes on.
/// Where a process of its own is not available (neither Unix nor Windows) this is [`load`].
pub fn load_sandboxed(
    info: &PluginInfo,
    sample_rate: f64,
    max_block: usize,
    program: &Path,
) -> Result<Instance, Error> {
    #[cfg(any(unix, windows))]
    {
        let block = max_block.clamp(1, sandbox::MAX_BLOCK);
        sandbox::Remote::start(info, sample_rate, block, program).map(Instance::remote)
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = program;
        load(info, sample_rate, max_block)
    }
}

/// When the arguments are those of a plug-in's own process ([`HOST_ARG`]), runs it and never
/// returns; otherwise returns at once. A program passed to [`load_sandboxed`] calls this first.
pub fn serve_if_requested(args: &[std::ffi::OsString]) {
    #[cfg(any(unix, windows))]
    if let Some(at) = args.iter().position(|a| a == HOST_ARG) {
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
