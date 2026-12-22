//! A plug-in in a process of its own (Logic does this for Audio Units on Apple silicon): if the
//! plug-in crashes or hangs, the process dies or falls behind, and Pro Wave goes on with the
//! sound passing through the slot.
//!
//! Two halves. [`Remote`] (`remote.rs`, with the audio thread's [`RemoteProcessor`] in
//! `processor.rs`, and `launch.rs`, which starts the process) is the side inside Pro Wave. [`serve`] (`serve.rs`) is the plug-in's process:
//! it restricts itself (`restrict.rs`; on Windows in strict mode it is also started inside an
//! AppContainer, `spawn.rs`), loads the plug-in the ordinary way ([`crate::load`]) and
//! answers.
//!
//! **Sound and notes** cross in shared memory. The audio thread writes a block, raises a
//! semaphore and spins until the other process has answered (about the time of a thread switch).
//! If the answer does not come in [`processor::WAIT`], that block passes dry and no more are
//! sent until the plug-in has caught up, so a plug-in that hangs costs one late block and is
//! then out of the way (and after a few seconds its process is ended, see `remote.rs`). Nothing
//! on the audio thread allocates or takes a lock; raising the semaphore is its one system call
//! for each block.
//!
//! **Everything else** (parameters, state, the window) is lines of text on the process's pipes:
//! a request gets one answer (`r` lines), and the process reports what changes on its own (`e`
//! lines: a parameter its window moved, its latency, its window closing). The process ends when
//! its input closes, so it never outlives Pro Wave.

#[cfg(windows)]
mod appcontainer;
#[cfg(windows)]
mod cmdline;
#[cfg(windows)]
mod contained;
#[cfg(any(unix, windows))]
mod heartbeat;
#[cfg(any(unix, windows))]
mod ipc;
#[cfg(any(unix, windows))]
mod launch;
#[cfg(any(unix, windows))]
mod priority;
#[cfg(any(unix, windows))]
mod processor;
#[cfg(any(unix, windows))]
mod remote;
mod restrict;
#[cfg(any(unix, windows))]
mod serve;
mod spawn;

#[cfg(any(unix, windows))]
pub(crate) use processor::RemoteProcessor;
#[cfg(any(unix, windows))]
pub(crate) use remote::Remote;
pub(crate) use restrict::restrict;
pub use restrict::restrict_this_process;
#[cfg(any(unix, windows))]
pub(crate) use serve::serve;
pub(crate) use spawn::{spawn, Spawn};

#[cfg(any(unix, windows))]
use crate::{MAX_CHANGES, MAX_EVENTS};
#[cfg(any(unix, windows))]
use std::sync::atomic::{AtomicU32, AtomicU64};

/// The largest block that crosses in one exchange.
#[cfg(any(unix, windows))]
pub(crate) const MAX_BLOCK: usize = 1024;

/// What both processes map. Only atomics and plain numbers: either side may stop at any point.
#[cfg(any(unix, windows))]
#[repr(C)]
struct Shared {
    /// The number of the block the audio thread asked for, and of the last one done.
    asked: AtomicU32,
    done: AtomicU32,
    frames: AtomicU32,
    reset: AtomicU32,
    quit: AtomicU32,
    /// Counted up by the plug-in process's main thread each time it goes round (its
    /// heartbeat).
    beats: AtomicU32,
    change_count: AtomicU32,
    event_count: AtomicU32,
    /// The block's parameter moves, in time order: parameter index, position as `f32` bits,
    /// frame.
    changes: [[AtomicU32; 3]; MAX_CHANGES],
    /// MIDI messages of the block ([`crate::MidiEvent::to_word`]).
    events: [AtomicU64; MAX_EVENTS],
    /// The block: sound in, the plug-in's sound out, as `f32` bits.
    audio: [[AtomicU32; MAX_BLOCK]; 2],
    /// The extra outputs of an instrument after the block, pair by pair.
    extra: [[[AtomicU32; MAX_BLOCK]; 2]; crate::MAX_EXTRA_OUTPUTS],
    /// Frames of side chain in `side` for this block (0: none).
    side_frames: AtomicU32,
    /// The side chain's signal, as `f32` bits.
    side: [[AtomicU32; MAX_BLOCK]; 2],
    /// Where the song is at the block's first frame ([`crate::SongPosition::to_words`]).
    position: [AtomicU64; crate::song_position::WORDS],
}

/// Starts `command` without a console window of its own (Windows).
pub(crate) fn hide_console(command: &mut std::process::Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(not(windows))]
    let _ = command;
}

#[cfg(any(unix, windows))]
fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    bytes.iter().fold(String::new(), |mut out, b| {
        let _ = write!(out, "{b:02x}");
        out
    })
}

#[cfg(any(unix, windows))]
fn unhex(text: &str) -> Option<Vec<u8>> {
    if !text.is_ascii() || !text.len().is_multiple_of(2) {
        return None;
    }
    (0..text.len() / 2)
        .map(|i| u8::from_str_radix(&text[i * 2..i * 2 + 2], 16).ok())
        .collect()
}

/// A text for one field of a line: tabs and line ends become spaces.
#[cfg(any(unix, windows))]
fn field(text: &str) -> String {
    text.replace(['\t', '\n', '\r'], " ")
}
