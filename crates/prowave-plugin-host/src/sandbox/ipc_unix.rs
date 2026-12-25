//! Unix: POSIX shared memory and a named semaphore.

use super::super::Shared;
use std::ffi::CString;

/// The shared memory, mapped. `owner` made it and takes its name away at the end.
pub(crate) struct Map {
    shared: *mut Shared,
    name: CString,
    owner: bool,
}

// SAFETY: `shared` points to a mapping that lives as long as `Map`, and `Shared` is all atomics.
unsafe impl Send for Map {}
// SAFETY: as above.
unsafe impl Sync for Map {}

impl Map {
    pub(crate) fn open(name: &str, create: bool) -> Option<Map> {
        let name = CString::new(name).ok()?;
        let size = std::mem::size_of::<Shared>();
        let flags = if create {
            libc::O_CREAT | libc::O_EXCL | libc::O_RDWR
        } else {
            libc::O_RDWR
        };
        // SAFETY: `name` is NUL-terminated; the mode is the variadic argument `shm_open` reads
        // when it creates. A new object is zero-filled by `ftruncate`, and all-zero is a valid
        // `Shared`.
        unsafe {
            let fd = libc::shm_open(name.as_ptr(), flags, 0o600 as libc::c_uint);
            if fd < 0 {
                return None;
            }
            if create && libc::ftruncate(fd, size as libc::off_t) != 0 {
                libc::close(fd);
                libc::shm_unlink(name.as_ptr());
                return None;
            }
            let at = libc::mmap(
                std::ptr::null_mut(),
                size,
                libc::PROT_READ | libc::PROT_WRITE,
                libc::MAP_SHARED,
                fd,
                0,
            );
            libc::close(fd);
            if at == libc::MAP_FAILED {
                if create {
                    libc::shm_unlink(name.as_ptr());
                }
                return None;
            }
            Some(Map {
                shared: at.cast(),
                name,
                owner: create,
            })
        }
    }

    pub(crate) fn get(&self) -> &Shared {
        // SAFETY: the mapping lives as long as `self` and is at least one `Shared` long.
        unsafe { &*self.shared }
    }
}

impl Drop for Map {
    fn drop(&mut self) {
        // SAFETY: the mapping was made by `open` with this size; the name is ours to remove.
        unsafe {
            libc::munmap(self.shared.cast(), std::mem::size_of::<Shared>());
            if self.owner {
                libc::shm_unlink(self.name.as_ptr());
            }
        }
    }
}

/// The named semaphore that wakes the plug-in's audio thread.
pub(crate) struct Wake {
    sem: *mut libc::sem_t,
    name: CString,
    owner: bool,
}

// SAFETY: a POSIX semaphore may be posted and waited on from any thread.
unsafe impl Send for Wake {}
// SAFETY: as above.
unsafe impl Sync for Wake {}

impl Wake {
    pub(crate) fn open(name: &str, create: bool) -> Option<Wake> {
        let name = CString::new(name).ok()?;
        // SAFETY: `name` is NUL-terminated; the mode and first value are the variadic arguments
        // `sem_open` reads when it creates.
        let sem = unsafe {
            if create {
                libc::sem_open(
                    name.as_ptr(),
                    libc::O_CREAT | libc::O_EXCL,
                    0o600 as libc::c_uint,
                    0 as libc::c_uint,
                )
            } else {
                libc::sem_open(name.as_ptr(), 0)
            }
        };
        (sem != libc::SEM_FAILED).then_some(Wake {
            sem,
            name,
            owner: create,
        })
    }

    pub(crate) fn post(&self) {
        // SAFETY: `sem` is open until `drop`.
        unsafe { libc::sem_post(self.sem) };
    }

    /// Waits until the other side posts (an interrupted wait starts again).
    pub(crate) fn wait(&self) {
        // SAFETY: `sem` is open until `drop`.
        while unsafe { libc::sem_wait(self.sem) } != 0 {
            if std::io::Error::last_os_error().kind() != std::io::ErrorKind::Interrupted {
                break;
            }
        }
    }
}

impl Drop for Wake {
    fn drop(&mut self) {
        // SAFETY: `sem` came from `sem_open`; the name is ours to remove.
        unsafe {
            libc::sem_close(self.sem);
            if self.owner {
                libc::sem_unlink(self.name.as_ptr());
            }
        }
    }
}

/// Takes the process's standard output for the protocol and points the plug-in's prints at
/// standard error instead.
pub(crate) fn take_stdout() -> std::fs::File {
    use std::os::fd::FromRawFd;
    // SAFETY: descriptors 1 and 2 are open in a process started with pipes; the copy of 1 is
    // owned by the `File` made from it.
    unsafe {
        let copy = libc::dup(1);
        libc::dup2(2, 1);
        std::fs::File::from_raw_fd(if copy < 0 { 1 } else { copy })
    }
}
