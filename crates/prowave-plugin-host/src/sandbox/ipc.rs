//! What the two processes share, on each system: a block of memory, a semaphore, and the
//! process's standard output kept for the protocol.

#[cfg(unix)]
#[path = "ipc_unix.rs"]
mod system;
#[cfg(windows)]
#[path = "ipc_windows.rs"]
mod system;

pub(super) use system::{take_stdout, Map, Wake};

/// The names of one plug-in's shared memory and semaphore (macOS allows 31 characters).
pub(super) fn names(number: u32) -> (String, String) {
    let tag = format!("{}-{number}", std::process::id());
    #[cfg(unix)]
    {
        (format!("/pwm-{tag}"), format!("/pws-{tag}"))
    }
    #[cfg(windows)]
    {
        (format!("Local\\pwm-{tag}"), format!("Local\\pws-{tag}"))
    }
}
