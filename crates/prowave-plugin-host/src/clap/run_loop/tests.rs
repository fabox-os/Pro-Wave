use super::*;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};

static FIRED: AtomicU32 = AtomicU32::new(0);
#[cfg(unix)]
static READ: AtomicU32 = AtomicU32::new(0);

unsafe extern "C" fn on_timer(_: *const Plugin, id: u32) {
    FIRED.fetch_add(id, Ordering::SeqCst);
}

#[cfg(unix)]
unsafe extern "C" fn on_fd(_: *const Plugin, _: i32, flags: u32) {
    READ.fetch_add(flags, Ordering::SeqCst);
}

fn host() -> (Box<super::super::HostState>, Box<Host>) {
    let state = Box::new(super::super::HostState {
        callback: AtomicBool::new(false),
        resize: AtomicU64::new(0),
        run_loop: RunLoop::default(),
    });
    let host = super::super::host_for(&state);
    (state, host)
}

#[test]
fn timers_and_descriptors_call_the_plug_in_until_they_are_dropped() {
    let (state, host) = host();
    let timers = PluginTimers {
        on_timer: Some(on_timer),
    };
    let mut id = 0;
    // SAFETY: `host` points at `state`; `id` is writable.
    assert!(unsafe { register_timer(&*host, 1, &mut id) });
    assert_eq!(id, 1);
    let pump = |fds: *const PluginFds| {
        // SAFETY: the callbacks above ignore the plug-in pointer.
        unsafe { state.run_loop.pump(std::ptr::null(), &timers, fds) };
    };
    pump(std::ptr::null());
    assert_eq!(FIRED.load(Ordering::SeqCst), 0, "not due yet");
    std::thread::sleep(MIN_PERIOD * 2);
    pump(std::ptr::null());
    assert_eq!(FIRED.load(Ordering::SeqCst), 1);
    // SAFETY: as above.
    assert!(unsafe { unregister_timer(&*host, id) });
    // SAFETY: as above.
    assert!(!unsafe { unregister_timer(&*host, id) });
    std::thread::sleep(MIN_PERIOD * 2);
    pump(std::ptr::null());
    assert_eq!(FIRED.load(Ordering::SeqCst), 1);

    #[cfg(unix)]
    {
        use std::io::Write;
        use std::os::fd::AsRawFd;
        let Ok((read, mut write)) = std::os::unix::net::UnixStream::pair() else {
            panic!("a socket pair");
        };
        let fds = PluginFds { on_fd: Some(on_fd) };
        // SAFETY: as above.
        assert!(unsafe { register_fd(&*host, read.as_raw_fd(), FD_READ) });
        pump(&fds);
        assert_eq!(READ.load(Ordering::SeqCst), 0, "nothing to read");
        assert!(write.write_all(b"x").is_ok());
        pump(&fds);
        assert_eq!(READ.load(Ordering::SeqCst), FD_READ);
        // SAFETY: as above.
        assert!(unsafe { unregister_fd(&*host, read.as_raw_fd()) });
        pump(&fds);
        assert_eq!(READ.load(Ordering::SeqCst), FD_READ);
    }
}
