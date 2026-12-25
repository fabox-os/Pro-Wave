//! The event loop a CLAP plug-in's window asks of its host: `clap.timer-support` and, on Unix,
//! `clap.posix-fd-support`. Most windows on Linux redraw from a timer and do not open without
//! one. The main thread's `main_idle` runs it.

use super::{host_state, Host, Plugin};
use std::ffi::{c_void, CStr};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Registrations a plug-in may hold, of each kind.
const MAX_REGISTRATIONS: usize = 64;
/// A shorter period is raised to this (CLAP lets the host choose a floor).
const MIN_PERIOD: Duration = Duration::from_millis(8);

/// `clap_host_timer_support`.
#[repr(C)]
struct HostTimers {
    register: unsafe extern "C" fn(*const Host, u32, *mut u32) -> bool,
    unregister: unsafe extern "C" fn(*const Host, u32) -> bool,
}

/// `clap_host_posix_fd_support`.
#[cfg(unix)]
#[repr(C)]
struct HostFds {
    register: unsafe extern "C" fn(*const Host, i32, u32) -> bool,
    modify: unsafe extern "C" fn(*const Host, i32, u32) -> bool,
    unregister: unsafe extern "C" fn(*const Host, i32) -> bool,
}

/// `clap_plugin_timer_support`.
#[repr(C)]
pub(super) struct PluginTimers {
    on_timer: Option<unsafe extern "C" fn(*const Plugin, u32)>,
}

/// `clap_plugin_posix_fd_support`.
#[repr(C)]
pub(super) struct PluginFds {
    on_fd: Option<unsafe extern "C" fn(*const Plugin, i32, u32)>,
}

static HOST_TIMERS: HostTimers = HostTimers {
    register: register_timer,
    unregister: unregister_timer,
};

#[cfg(unix)]
static HOST_FDS: HostFds = HostFds {
    register: register_fd,
    modify: modify_fd,
    unregister: unregister_fd,
};

/// The host's side of the extension called `name`, if it is one of the loop's.
pub(super) fn host_side(name: &CStr) -> Option<*const c_void> {
    if name == c"clap.timer-support" {
        return Some(std::ptr::from_ref(&HOST_TIMERS).cast());
    }
    #[cfg(unix)]
    if name == c"clap.posix-fd-support" {
        return Some(std::ptr::from_ref(&HOST_FDS).cast());
    }
    None
}

struct Timer {
    id: u32,
    period: Duration,
    due: Instant,
}

#[derive(Default)]
struct Registrations {
    timers: Vec<Timer>,
    /// Descriptor and `CLAP_POSIX_FD_*` flags.
    #[cfg(unix)]
    fds: Vec<(i32, u32)>,
    next_timer: u32,
}

/// What one plug-in registered.
#[derive(Default)]
pub(super) struct RunLoop(Mutex<Registrations>);

impl RunLoop {
    fn with<T>(&self, f: impl FnOnce(&mut Registrations) -> T) -> Option<T> {
        self.0.lock().ok().map(|mut r| f(&mut r))
    }

    /// Calls the plug-in for its elapsed timers and ready descriptors. A callback may register
    /// or unregister, so nothing is locked while it runs.
    ///
    /// # Safety
    /// `plugin` is live, `timers` and `fds` are null or its own extensions, and this is the
    /// plug-in's main thread.
    pub(super) unsafe fn pump(
        &self,
        plugin: *const Plugin,
        timers: *const PluginTimers,
        fds: *const PluginFds,
    ) {
        let now = Instant::now();
        let due = self.with(|r| {
            let mut due = Vec::new();
            for timer in r.timers.iter_mut().filter(|t| t.due <= now) {
                due.push(timer.id);
                timer.due = now + timer.period;
            }
            due
        });
        // SAFETY: a non-null extension is static data of the plug-in (the caller's contract).
        if let Some(on_timer) = unsafe { timers.as_ref() }.and_then(|e| e.on_timer) {
            for id in due.unwrap_or_default() {
                if self.with(|r| r.timers.iter().any(|t| t.id == id)) == Some(true) {
                    // SAFETY: the plug-in's main thread, with a timer it holds.
                    unsafe { on_timer(plugin, id) };
                }
            }
        }
        #[cfg(unix)]
        // SAFETY: as above.
        if let Some(on_fd) = unsafe { fds.as_ref() }.and_then(|e| e.on_fd) {
            for (fd, flags) in self.ready() {
                if self.with(|r| r.fds.iter().any(|(f, _)| *f == fd)) == Some(true) {
                    // SAFETY: the plug-in's main thread, with a descriptor it registered.
                    unsafe { on_fd(plugin, fd, flags) };
                }
            }
        }
        #[cfg(not(unix))]
        let _ = fds;
    }

    /// The registered descriptors with something to say now, and what.
    #[cfg(unix)]
    fn ready(&self) -> Vec<(i32, u32)> {
        let watched = self.with(|r| r.fds.clone()).unwrap_or_default();
        let mut polled: Vec<libc::pollfd> = watched
            .iter()
            .map(|&(fd, flags)| libc::pollfd {
                fd,
                events: if flags & FD_READ != 0 {
                    libc::POLLIN
                } else {
                    0
                } | if flags & FD_WRITE != 0 {
                    libc::POLLOUT
                } else {
                    0
                },
                revents: 0,
            })
            .collect();
        if polled.is_empty() {
            return Vec::new();
        }
        // SAFETY: `polled` is writable for its length; no waiting.
        let ready = unsafe { libc::poll(polled.as_mut_ptr(), polled.len() as libc::nfds_t, 0) };
        if ready <= 0 {
            return Vec::new();
        }
        polled
            .iter()
            .filter_map(|p| {
                let mut flags = 0;
                if p.revents & libc::POLLIN != 0 {
                    flags |= FD_READ;
                }
                if p.revents & libc::POLLOUT != 0 {
                    flags |= FD_WRITE;
                }
                if p.revents & (libc::POLLERR | libc::POLLHUP) != 0 {
                    flags |= FD_ERROR;
                }
                (flags != 0).then_some((p.fd, flags))
            })
            .collect()
    }
}

#[cfg(unix)]
const FD_READ: u32 = 1;
#[cfg(unix)]
const FD_WRITE: u32 = 2;
#[cfg(unix)]
const FD_ERROR: u32 = 4;

/// The loop of the plug-in that `host` was made for.
///
/// # Safety
/// As [`host_state`].
unsafe fn of<'a>(host: *const Host) -> Option<&'a RunLoop> {
    // SAFETY: the caller's contract.
    unsafe { host_state(host) }.map(|state| &state.run_loop)
}

unsafe extern "C" fn register_timer(host: *const Host, period_ms: u32, id: *mut u32) -> bool {
    // SAFETY: the plug-in passes the host it was made with.
    let Some(run) = (unsafe { of(host) }) else {
        return false;
    };
    if id.is_null() {
        return false;
    }
    let period = Duration::from_millis(u64::from(period_ms)).max(MIN_PERIOD);
    let made = run.with(|r| {
        if r.timers.len() >= MAX_REGISTRATIONS {
            return None;
        }
        r.next_timer = r.next_timer.wrapping_add(1);
        r.timers.push(Timer {
            id: r.next_timer,
            period,
            due: Instant::now() + period,
        });
        Some(r.next_timer)
    });
    match made.flatten() {
        Some(made) => {
            // SAFETY: the plug-in's out argument, writable for one id.
            unsafe { *id = made };
            true
        }
        None => false,
    }
}

unsafe extern "C" fn unregister_timer(host: *const Host, id: u32) -> bool {
    // SAFETY: as in `register_timer`.
    let Some(run) = (unsafe { of(host) }) else {
        return false;
    };
    run.with(|r| {
        let before = r.timers.len();
        r.timers.retain(|t| t.id != id);
        r.timers.len() < before
    }) == Some(true)
}

#[cfg(unix)]
unsafe extern "C" fn register_fd(host: *const Host, fd: i32, flags: u32) -> bool {
    // SAFETY: as in `register_timer`.
    let Some(run) = (unsafe { of(host) }) else {
        return false;
    };
    fd >= 0
        && run.with(|r| {
            let new = r.fds.len() < MAX_REGISTRATIONS && !r.fds.iter().any(|(f, _)| *f == fd);
            if new {
                r.fds.push((fd, flags));
            }
            new
        }) == Some(true)
}

#[cfg(unix)]
unsafe extern "C" fn modify_fd(host: *const Host, fd: i32, flags: u32) -> bool {
    // SAFETY: as in `register_timer`.
    let Some(run) = (unsafe { of(host) }) else {
        return false;
    };
    run.with(|r| {
        let found = r.fds.iter_mut().find(|(f, _)| *f == fd);
        found.map(|entry| entry.1 = flags).is_some()
    }) == Some(true)
}

#[cfg(unix)]
unsafe extern "C" fn unregister_fd(host: *const Host, fd: i32) -> bool {
    // SAFETY: as in `register_timer`.
    let Some(run) = (unsafe { of(host) }) else {
        return false;
    };
    run.with(|r| {
        let before = r.fds.len();
        r.fds.retain(|(f, _)| *f != fd);
        r.fds.len() < before
    }) == Some(true)
}

#[cfg(test)]
mod tests;
