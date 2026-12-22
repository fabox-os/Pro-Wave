//! Windows: a paging-file mapping and a named semaphore, declared by hand (kernel32).

use super::super::Shared;
use std::ffi::c_void;
use std::os::windows::ffi::OsStrExt;

type Handle = *mut c_void;

const INVALID_HANDLE_VALUE: Handle = -1isize as Handle;
const PAGE_READWRITE: u32 = 0x04;
const FILE_MAP_ALL_ACCESS: u32 = 0x000F_001F;
const SEMAPHORE_MODIFY_STATE: u32 = 0x0002;
const SYNCHRONIZE: u32 = 0x0010_0000;
const INFINITE: u32 = 0xFFFF_FFFF;
const ERROR_ALREADY_EXISTS: u32 = 183;

#[link(name = "kernel32")]
extern "system" {
    fn CreateFileMappingW(
        file: Handle,
        attributes: *const c_void,
        protect: u32,
        size_high: u32,
        size_low: u32,
        name: *const u16,
    ) -> Handle;
    fn OpenFileMappingW(access: u32, inherit: i32, name: *const u16) -> Handle;
    fn MapViewOfFile(
        mapping: Handle,
        access: u32,
        offset_high: u32,
        offset_low: u32,
        bytes: usize,
    ) -> *mut c_void;
    fn UnmapViewOfFile(base: *const c_void) -> i32;
    fn CreateSemaphoreW(
        attributes: *const c_void,
        initial: i32,
        maximum: i32,
        name: *const u16,
    ) -> Handle;
    fn OpenSemaphoreW(access: u32, inherit: i32, name: *const u16) -> Handle;
    fn ReleaseSemaphore(semaphore: Handle, count: i32, previous: *mut i32) -> i32;
    fn WaitForSingleObject(handle: Handle, milliseconds: u32) -> u32;
    fn CloseHandle(handle: Handle) -> i32;
    fn GetLastError() -> u32;
    fn SetStdHandle(which: u32, handle: Handle) -> i32;
    fn GetCurrentProcess() -> Handle;
    fn DuplicateHandle(
        from: Handle,
        handle: Handle,
        to: Handle,
        out: *mut Handle,
        access: u32,
        inherit: i32,
        options: u32,
    ) -> i32;
}

/// A process in an AppContainer is not given names but handles it inherited, written
/// "handle:<number>". A copy of the handle named is returned (the caller closes it); `None`
/// for an ordinary name.
fn inherited(name: &str) -> Option<Handle> {
    let number: usize = name.strip_prefix("handle:")?.parse().ok()?;
    const DUPLICATE_SAME_ACCESS: u32 = 2;
    let mut copy = std::ptr::null_mut();
    // SAFETY: the number came from the process that started this one, which made the handle
    // inheritable; a wrong one fails. `copy` is writable.
    let ok = unsafe {
        DuplicateHandle(
            GetCurrentProcess(),
            number as Handle,
            GetCurrentProcess(),
            &mut copy,
            0,
            0,
            DUPLICATE_SAME_ACCESS,
        )
    };
    Some(if ok == 0 { std::ptr::null_mut() } else { copy })
}

fn wide(text: &str) -> Vec<u16> {
    std::ffi::OsStr::new(text)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

/// The shared memory, mapped. It goes away when the last handle on it closes.
pub(crate) struct Map {
    mapping: Handle,
    shared: *mut Shared,
}

// SAFETY: `shared` points to a mapping that lives as long as `Map`, and `Shared` is all atomics.
unsafe impl Send for Map {}
// SAFETY: as above.
unsafe impl Sync for Map {}

impl Map {
    /// The mapping's handle, for a process that is to inherit it.
    pub(crate) fn raw(&self) -> isize {
        self.mapping as isize
    }

    pub(crate) fn open(name: &str, create: bool) -> Option<Map> {
        let given = inherited(name);
        let name = wide(name);
        let size = std::mem::size_of::<Shared>();
        // SAFETY: `name` is NUL-terminated and lives for the calls; a new paging-file mapping is
        // zero-filled, and all-zero is a valid `Shared`.
        unsafe {
            let mapping = if let Some(handle) = given {
                handle
            } else if create {
                let mapping = CreateFileMappingW(
                    INVALID_HANDLE_VALUE,
                    std::ptr::null(),
                    PAGE_READWRITE,
                    (size as u64 >> 32) as u32,
                    size as u32,
                    name.as_ptr(),
                );
                if !mapping.is_null() && GetLastError() == ERROR_ALREADY_EXISTS {
                    CloseHandle(mapping);
                    return None;
                }
                mapping
            } else {
                OpenFileMappingW(FILE_MAP_ALL_ACCESS, 0, name.as_ptr())
            };
            if mapping.is_null() {
                return None;
            }
            let view = MapViewOfFile(mapping, FILE_MAP_ALL_ACCESS, 0, 0, size);
            if view.is_null() {
                CloseHandle(mapping);
                return None;
            }
            Some(Map {
                mapping,
                shared: view.cast(),
            })
        }
    }

    pub(crate) fn get(&self) -> &Shared {
        // SAFETY: the view lives as long as `self` and is at least one `Shared` long.
        unsafe { &*self.shared }
    }
}

impl Drop for Map {
    fn drop(&mut self) {
        // SAFETY: the view and handle came from `open`.
        unsafe {
            UnmapViewOfFile(self.shared.cast());
            CloseHandle(self.mapping);
        }
    }
}

/// The named semaphore that wakes the plug-in's audio thread.
pub(crate) struct Wake(Handle);

// SAFETY: a semaphore may be released and waited on from any thread.
unsafe impl Send for Wake {}
// SAFETY: as above.
unsafe impl Sync for Wake {}

impl Wake {
    /// The semaphore's handle, for a process that is to inherit it.
    pub(crate) fn raw(&self) -> isize {
        self.0 as isize
    }

    pub(crate) fn open(name: &str, create: bool) -> Option<Wake> {
        if let Some(handle) = inherited(name) {
            return (!handle.is_null()).then_some(Wake(handle));
        }
        let name = wide(name);
        // SAFETY: `name` is NUL-terminated and lives for the call.
        let handle = unsafe {
            if create {
                CreateSemaphoreW(std::ptr::null(), 0, i32::MAX, name.as_ptr())
            } else {
                OpenSemaphoreW(SEMAPHORE_MODIFY_STATE | SYNCHRONIZE, 0, name.as_ptr())
            }
        };
        (!handle.is_null()).then_some(Wake(handle))
    }

    pub(crate) fn post(&self) {
        // SAFETY: the handle is open until `drop`.
        unsafe { ReleaseSemaphore(self.0, 1, std::ptr::null_mut()) };
    }

    /// Waits until the other side posts.
    pub(crate) fn wait(&self) {
        // SAFETY: the handle is open until `drop`.
        unsafe { WaitForSingleObject(self.0, INFINITE) };
    }
}

impl Drop for Wake {
    fn drop(&mut self) {
        // SAFETY: the handle came from `open`.
        unsafe { CloseHandle(self.0) };
    }
}

// The C runtime's descriptor functions: a plug-in's `printf` writes to descriptor 1.
extern "C" {
    fn _dup(descriptor: i32) -> i32;
    fn _dup2(from: i32, to: i32) -> i32;
    fn _get_osfhandle(descriptor: i32) -> isize;
}

/// Takes the process's standard output for the protocol and points the plug-in's prints at
/// standard error instead.
pub(crate) fn take_stdout() -> std::fs::File {
    use std::os::windows::io::{AsRawHandle, FromRawHandle};
    // SAFETY: the standard handles of a process started with pipes; the handle of the copy of
    // descriptor 1 stays open (the descriptor is never closed) and the `File` is never dropped
    // before the process ends.
    unsafe {
        let copy = _dup(1);
        _dup2(2, 1);
        let handle = if copy < 0 {
            std::io::stdout().as_raw_handle()
        } else {
            _get_osfhandle(copy) as Handle
        };
        const STD_OUTPUT_HANDLE: u32 = -11i32 as u32;
        SetStdHandle(STD_OUTPUT_HANDLE, std::io::stderr().as_raw_handle());
        std::fs::File::from_raw_handle(handle)
    }
}
