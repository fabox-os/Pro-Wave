//! Windows IPC backend for the same instrument shared-memory transport as UNIX. Named objects
//! live in the current Windows session, use the process default ACL, and are released when the
//! last handle closes. No file on disk and no inheritable mapping handles.
use super::Shared;
use std::{
    io::Write,
    os::windows::io::{FromRawHandle, RawHandle},
    process::ChildStdin,
    sync::mpsc::{self, SyncSender},
    time::Instant,
};
use windows_sys::Win32::{
    Foundation::{
        CloseHandle, DuplicateHandle, GetLastError, SetLastError, DUPLICATE_SAME_ACCESS,
        ERROR_ALREADY_EXISTS, HANDLE, INVALID_HANDLE_VALUE,
    },
    System::{
        Console::{GetStdHandle, SetStdHandle, STD_ERROR_HANDLE, STD_OUTPUT_HANDLE},
        Memory::{
            CreateFileMappingW, MapViewOfFile, OpenFileMappingW, UnmapViewOfFile,
            FILE_MAP_ALL_ACCESS, MEMORY_MAPPED_VIEW_ADDRESS, PAGE_READWRITE,
        },
        Threading::{
            CreateSemaphoreW, GetCurrentProcess, OpenSemaphoreW, ReleaseSemaphore,
            WaitForSingleObject, INFINITE, SEMAPHORE_ALL_ACCESS,
        },
    },
};
fn name(s: &str) -> Vec<u16> {
    format!("Local\\ProWave-{}", s.trim_start_matches('/'))
        .encode_utf16()
        .chain(Some(0))
        .collect()
}
pub(super) struct Map {
    handle: HANDLE,
    view: MEMORY_MAPPED_VIEW_ADDRESS,
}
// SAFETY: mapped bytes are Shared, containing only atomics; view and handle remain valid until Drop.
unsafe impl Send for Map {}
// SAFETY: same ownership contract; both endpoints communicate via atomics.
unsafe impl Sync for Map {}
impl Map {
    pub(super) fn open(s: &str, create: bool) -> Option<Self> {
        let name = name(s);
        let size = std::mem::size_of::<Shared>();
        // SAFETY: name is UTF-16/NUL; pagefile mapping is read/write and newly created pages are
        // zero-initialized. An existing name is rejected on creation to avoid stale/foreign data.
        unsafe {
            if create {
                SetLastError(0);
            }
            let h = if create {
                CreateFileMappingW(
                    INVALID_HANDLE_VALUE,
                    std::ptr::null(),
                    PAGE_READWRITE,
                    0,
                    size as u32,
                    name.as_ptr(),
                )
            } else {
                OpenFileMappingW(FILE_MAP_ALL_ACCESS, 0, name.as_ptr())
            };
            let already = create && GetLastError() == ERROR_ALREADY_EXISTS;
            if h.is_null() {
                return None;
            }
            if already {
                CloseHandle(h);
                return None;
            }
            let view = MapViewOfFile(h, FILE_MAP_ALL_ACCESS, 0, 0, size);
            if view.Value.is_null() {
                CloseHandle(h);
                return None;
            }
            Some(Self { handle: h, view })
        }
    }
    pub(super) fn get(&self) -> &Shared {
        // SAFETY: successful MapViewOfFile created at least sizeof Shared readable/writable bytes.
        unsafe { &*self.view.Value.cast::<Shared>() }
    }
}
impl Drop for Map {
    fn drop(&mut self) {
        /* SAFETY: both resources were successfully acquired and owned exclusively. */
        unsafe {
            UnmapViewOfFile(self.view);
            CloseHandle(self.handle);
        }
    }
}
pub(super) struct Wake {
    handle: HANDLE,
}
// SAFETY: semaphore supports cross-thread wait/release; handle remains open until Drop.
unsafe impl Send for Wake {}
// SAFETY: same as above.
unsafe impl Sync for Wake {}
impl Wake {
    pub(super) fn open(s: &str, create: bool) -> Option<Self> {
        let name = name(s);
        // SAFETY: UTF-16/NUL name, bounded semaphore count, no inherited handles.
        unsafe {
            if create {
                SetLastError(0);
            }
            let h = if create {
                CreateSemaphoreW(std::ptr::null(), 0, i32::MAX, name.as_ptr())
            } else {
                OpenSemaphoreW(SEMAPHORE_ALL_ACCESS, 0, name.as_ptr())
            };
            let already = create && GetLastError() == ERROR_ALREADY_EXISTS;
            if h.is_null() {
                return None;
            }
            if already {
                CloseHandle(h);
                return None;
            }
            Some(Self { handle: h })
        }
    }
    pub(super) fn post(&self) {
        /* SAFETY: valid semaphore handle. */
        unsafe {
            ReleaseSemaphore(self.handle, 1, std::ptr::null_mut());
        }
    }
    pub(super) fn wait(&self) {
        /* SAFETY: valid semaphore handle. */
        unsafe {
            WaitForSingleObject(self.handle, INFINITE);
        }
    }
}
impl Drop for Wake {
    fn drop(&mut self) {
        /* SAFETY: exclusive owning handle. */
        unsafe {
            CloseHandle(self.handle);
        }
    }
}

/// Windows anonymous-pipe writes may block indefinitely. A dedicated worker owns stdin; the
/// controlling process waits only until an absolute deadline, then marks the instance dead.
/// Dropping the child kills it, closing the pipe and unblocking the detached writer.
pub(super) struct PipeWriter {
    tx: SyncSender<(String, SyncSender<bool>)>,
}
impl PipeWriter {
    pub(super) fn new(mut input: ChildStdin) -> Self {
        let (tx, rx) = mpsc::sync_channel::<(String, SyncSender<bool>)>(1);
        std::thread::spawn(move || {
            while let Ok((line, reply)) = rx.recv() {
                let ok = writeln!(input, "{line}")
                    .and_then(|_| input.flush())
                    .is_ok();
                let _ = reply.send(ok);
                if !ok {
                    break;
                }
            }
        });
        Self { tx }
    }
    pub(super) fn write_line(&self, line: &str, deadline: Instant) -> Option<()> {
        let (tx, rx) = mpsc::sync_channel(1);
        self.tx.try_send((line.to_owned(), tx)).ok()?;
        rx.recv_timeout(deadline.saturating_duration_since(Instant::now()))
            .ok()?
            .then_some(())
    }
}

/// Duplicate the original stdout handle for the protocol; redirect subsequent Win32 stdout
/// writes to stderr. Foreign native runtimes may cache their own stdout descriptor, so the
/// parent also ignores non-protocol output (as on UNIX).
/// The dedicated child must never show a modal crash/error dialog that blocks reaping.
pub(super) fn suppress_error_dialogs() {
    use windows_sys::Win32::System::Diagnostics::Debug::{
        SetErrorMode, SEM_FAILCRITICALERRORS, SEM_NOGPFAULTERRORBOX,
    };
    // SAFETY: affects only this dedicated plug-in child process.
    unsafe {
        SetErrorMode(SEM_NOGPFAULTERRORBOX | SEM_FAILCRITICALERRORS);
    }
}

pub(super) fn protocol_output() -> Option<std::fs::File> {
    // SAFETY: GetStdHandle returns process standard handles; DuplicateHandle creates an owned
    // non-inheritable handle suitable for File::from_raw_handle. No borrowed handles are closed.
    unsafe {
        let process = GetCurrentProcess();
        let stdout = GetStdHandle(STD_OUTPUT_HANDLE);
        let stderr = GetStdHandle(STD_ERROR_HANDLE);
        if stdout.is_null() || stdout == INVALID_HANDLE_VALUE {
            return None;
        }
        let mut copy = std::ptr::null_mut();
        if DuplicateHandle(
            process,
            stdout,
            process,
            &mut copy,
            0,
            0,
            DUPLICATE_SAME_ACCESS,
        ) == 0
        {
            return None;
        }
        if !stderr.is_null() && stderr != INVALID_HANDLE_VALUE {
            SetStdHandle(STD_OUTPUT_HANDLE, stderr);
        }
        Some(std::fs::File::from_raw_handle(copy as RawHandle))
    }
}
