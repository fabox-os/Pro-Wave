//! What a plug-in's own process (and the process that lists a file's plug-ins) may not do:
//! start other programs or interfere with the rest of the system, and, when asked to be strict,
//! reach the network (left open by default, as online licence checks need it). A plug-in
//! is native code the user installed, so this limits what a broken or hostile one can reach; it
//! is not a boundary against code that already runs with the user's rights elsewhere (files stay
//! readable and writable, since plug-ins keep presets and samples all over the home folder).
//!
//! Linux: a seccomp filter (`restrict_linux.rs`). macOS: a seatbelt profile
//! (`restrict_macos.rs`). Windows: a job object (`restrict_windows.rs`).

#[cfg(target_os = "linux")]
#[path = "restrict_linux.rs"]
mod system;
#[cfg(target_os = "macos")]
#[path = "restrict_macos.rs"]
mod system;
#[cfg(windows)]
#[path = "restrict_windows.rs"]
mod system;

/// `strict` also refuses the network (Linux and macOS); `off` leaves plug-in processes
/// unrestricted, for a plug-in that starts a program of its own.
const MODE_VARIABLE: &str = "PROWAVE_PLUGIN_SANDBOX";

/// Restricts the calling process (and every thread and child it starts) for good. Returns
/// whether the restriction is in place; a system that cannot do it leaves the process as it
/// was. A plug-in's process and the scanning child call this before they load anything.
pub fn restrict_this_process() -> bool {
    let mode = std::env::var_os(MODE_VARIABLE);
    if mode.as_ref().is_some_and(|v| v == "off") {
        return false;
    }
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    {
        system::apply(mode.is_some_and(|v| v == "strict"))
    }
    #[cfg(windows)]
    {
        system::apply()
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
    {
        false
    }
}
