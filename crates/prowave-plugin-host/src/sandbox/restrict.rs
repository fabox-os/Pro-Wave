//! What a plug-in's own process (and the process that lists a file's plug-ins) may not do:
//! start other programs or interfere with the rest of the system, and, when asked to be strict,
//! reach the network (left open by default, as online licence checks need it). A plug-in
//! is native code the user installed, so this limits what a broken or hostile one can reach; it
//! is not a boundary against code that already runs with the user's rights elsewhere (by
//! default files stay readable and writable, since plug-ins keep presets and samples all over
//! the home folder).
//!
//! Linux: a seccomp filter (`restrict_linux.rs`). macOS: a seatbelt profile
//! (`restrict_macos.rs`). Windows: a job object (`restrict_windows.rs`), and in strict mode an
//! AppContainer the process is started in (`appcontainer.rs`), which closes the user's files to
//! it as well.
//!
//! Strict mode fails closed: where it cannot be had, no plug-in is loaded.

#[cfg(target_os = "linux")]
#[path = "restrict_linux.rs"]
mod system;
#[cfg(target_os = "macos")]
#[path = "restrict_macos.rs"]
mod system;
#[cfg(windows)]
#[path = "restrict_windows.rs"]
mod system;

/// `strict` also refuses the network; `off` leaves plug-in processes unrestricted, for a
/// plug-in that starts a program of its own.
const MODE_VARIABLE: &str = "PROWAVE_PLUGIN_SANDBOX";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mode {
    Off,
    Normal,
    Strict,
}

/// The mode asked for in the environment (which a plug-in's process inherits).
pub(crate) fn mode() -> Mode {
    match std::env::var_os(MODE_VARIABLE) {
        Some(value) if value == "off" => Mode::Off,
        Some(value) if value == "strict" => Mode::Strict,
        _ => Mode::Normal,
    }
}

/// Restricts the calling process as the mode asks. `Ok(false)`: it is not restricted (switched
/// off, or the system cannot and strictness was not asked). `Err`: strictness was asked and
/// cannot be had, so no plug-in may be loaded; the text says why.
pub(crate) fn restrict() -> Result<bool, String> {
    let mode = mode();
    if mode == Mode::Off {
        return Ok(false);
    }
    #[cfg(any(target_os = "linux", target_os = "macos", windows))]
    let done = system::apply(mode == Mode::Strict);
    #[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
    let done: Result<(), String> = Err("this system has no sandbox".to_string());
    match done {
        Ok(()) => Ok(true),
        Err(why) if mode == Mode::Strict => Err(format!("the sandbox could not be set up: {why}")),
        Err(_) => Ok(false),
    }
}

/// Restricts the calling process (and every thread and child it starts) for good. Returns
/// whether the restriction is in place; a system that cannot do it leaves the process as it
/// was. A program that runs plug-in code in a process of its own calls this first.
pub fn restrict_this_process() -> bool {
    restrict().unwrap_or(false)
}
