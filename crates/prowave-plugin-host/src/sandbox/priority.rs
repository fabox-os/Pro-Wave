//! The scheduling of the plug-in process's audio thread, which the host's audio thread waits
//! for: ahead of ordinary work where the system lets a process ask that for itself.

#[cfg(target_os = "macos")]
pub(super) fn audio_thread() {
    // SAFETY: a plain request to the scheduler about the calling thread.
    unsafe {
        libc::pthread_set_qos_class_self_np(libc::qos_class_t::QOS_CLASS_USER_INTERACTIVE, 0);
    }
}

#[cfg(windows)]
pub(super) fn audio_thread() {
    use std::ffi::c_void;
    const TIME_CRITICAL: i32 = 15;
    #[link(name = "kernel32")]
    extern "system" {
        fn GetCurrentThread() -> *mut c_void;
        fn SetThreadPriority(thread: *mut c_void, priority: i32) -> i32;
    }
    // SAFETY: the pseudo handle of the calling thread and a documented priority.
    unsafe {
        SetThreadPriority(GetCurrentThread(), TIME_CRITICAL);
    }
}

#[cfg(not(any(target_os = "macos", windows)))]
pub(super) fn audio_thread() {}
