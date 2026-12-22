//! Windows: starting a process inside the AppContainer of `appcontainer.rs`, with its pipes,
//! the shared memory and the semaphore handed to it, and no right to start processes of its
//! own.

use super::appcontainer::{self, wide, Sid};
use super::cmdline;
use super::spawn::{Process, Spawn, Started};
use std::ffi::c_void;
use std::fs::File;
use std::io::{Error, Result};
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle, IntoRawHandle, OwnedHandle, RawHandle};
use std::sync::Mutex;

type Handle = *mut c_void;

const HANDLE_FLAG_INHERIT: u32 = 1;
const DUPLICATE_SAME_ACCESS: u32 = 2;
const EXTENDED_STARTUPINFO_PRESENT: u32 = 0x0008_0000;
const DETACHED_PROCESS: u32 = 0x0000_0008;
const USE_STD_HANDLES: u32 = 0x100;
const ATTRIBUTE_HANDLE_LIST: usize = 0x0002_0002;
const ATTRIBUTE_SECURITY_CAPABILITIES: usize = 0x0002_0009;
const ATTRIBUTE_CHILD_PROCESS_POLICY: usize = 0x0002_000E;
const CHILD_PROCESS_RESTRICTED: u32 = 1;
const GENERIC_WRITE: u32 = 0x4000_0000;
const SHARE_READ_WRITE: u32 = 3;
const OPEN_EXISTING: u32 = 3;
const WAIT_TIMEOUT: u32 = 0x102;

#[repr(C)]
struct SecurityCapabilities {
    container: Sid,
    capabilities: *const c_void,
    count: u32,
    reserved: u32,
}

#[repr(C)]
struct StartupInfo {
    size: u32,
    reserved: *mut u16,
    desktop: *mut u16,
    title: *mut u16,
    position_and_size: [u32; 4],
    console_size_and_fill: [u32; 3],
    flags: u32,
    show_window: u16,
    reserved_size: u16,
    reserved_bytes: *mut u8,
    input: Handle,
    output: Handle,
    error: Handle,
    attributes: *mut c_void,
}

#[repr(C)]
struct ProcessInformation {
    process: Handle,
    thread: Handle,
    process_id: u32,
    thread_id: u32,
}

#[link(name = "kernel32")]
extern "system" {
    fn CreatePipe(
        read: *mut Handle,
        write: *mut Handle,
        attributes: *const c_void,
        size: u32,
    ) -> i32;
    fn SetHandleInformation(handle: Handle, mask: u32, flags: u32) -> i32;
    fn DuplicateHandle(
        from: Handle,
        handle: Handle,
        to: Handle,
        out: *mut Handle,
        access: u32,
        inherit: i32,
        options: u32,
    ) -> i32;
    fn CreateFileW(
        name: *const u16,
        access: u32,
        share: u32,
        attributes: *const c_void,
        creation: u32,
        flags: u32,
        template: Handle,
    ) -> Handle;
    fn InitializeProcThreadAttributeList(
        list: *mut c_void,
        count: u32,
        flags: u32,
        size: *mut usize,
    ) -> i32;
    fn UpdateProcThreadAttribute(
        list: *mut c_void,
        flags: u32,
        attribute: usize,
        value: *const c_void,
        size: usize,
        previous: *mut c_void,
        returned: *mut usize,
    ) -> i32;
    fn DeleteProcThreadAttributeList(list: *mut c_void);
    fn CreateProcessW(
        application: *const u16,
        command_line: *mut u16,
        process_attributes: *const c_void,
        thread_attributes: *const c_void,
        inherit: i32,
        flags: u32,
        environment: *const c_void,
        directory: *const u16,
        startup: *const StartupInfo,
        information: *mut ProcessInformation,
    ) -> i32;
    fn GetSystemDirectoryW(buffer: *mut u16, size: u32) -> u32;
    fn GetCurrentProcess() -> Handle;
    fn WaitForSingleObject(handle: Handle, milliseconds: u32) -> u32;
    fn TerminateProcess(process: Handle, code: u32) -> i32;
    fn GetExitCodeProcess(process: Handle, code: *mut u32) -> i32;
}

/// A contained process.
pub(crate) struct Contained(OwnedHandle);

impl Contained {
    pub(crate) fn running(&mut self) -> bool {
        // SAFETY: the handle is open.
        unsafe { WaitForSingleObject(self.0.as_raw_handle(), 0) == WAIT_TIMEOUT }
    }

    pub(crate) fn end(&mut self) {
        // SAFETY: the handle is open; ending an ended process changes nothing.
        unsafe {
            TerminateProcess(self.0.as_raw_handle(), 1);
            WaitForSingleObject(self.0.as_raw_handle(), 5_000);
        }
    }

    pub(crate) fn status(&mut self) -> String {
        let mut code = 0u32;
        if self.running() {
            return "still running".to_string();
        }
        // SAFETY: the handle is open and `code` writable.
        unsafe { GetExitCodeProcess(self.0.as_raw_handle(), &mut code) };
        format!("exit code {code:#010x}")
    }
}

/// Nothing when `ok`, else the system's last error naming `what`.
fn check(ok: bool, what: &str) -> Result<()> {
    if ok {
        return Ok(());
    }
    let error = Error::last_os_error();
    Err(Error::other(format!("AppContainer, {what}: {error}")))
}

/// Takes ownership of a handle the system just made.
fn owned(handle: Handle, what: &str) -> Result<OwnedHandle> {
    check(!handle.is_null() && handle as isize != -1, what)?;
    // SAFETY: a new handle of this process that nothing else closes.
    Ok(unsafe { OwnedHandle::from_raw_handle(handle) })
}

/// A pipe, one of whose ends (`child_reads`: which) the child inherits.
fn pipe(child_reads: bool) -> Result<(OwnedHandle, OwnedHandle)> {
    let (mut read, mut write) = (std::ptr::null_mut(), std::ptr::null_mut());
    // SAFETY: writable outputs; no attributes, so neither end is inheritable yet.
    let ok = unsafe { CreatePipe(&mut read, &mut write, std::ptr::null(), 0) };
    check(ok != 0, "a pipe")?;
    let (read, write) = (owned(read, "a pipe")?, owned(write, "a pipe")?);
    let theirs = if child_reads { &read } else { &write };
    inheritable(theirs.as_raw_handle())?;
    Ok((read, write))
}

fn inheritable(handle: RawHandle) -> Result<()> {
    // SAFETY: an open handle of this process.
    let ok = unsafe { SetHandleInformation(handle, HANDLE_FLAG_INHERIT, HANDLE_FLAG_INHERIT) };
    check(ok != 0, "an inherited handle")
}

/// An inheritable copy of a handle this process keeps.
fn copy_for_child(handle: isize) -> Result<OwnedHandle> {
    let mut copy = std::ptr::null_mut();
    // SAFETY: the caller's handle is open for the call; `copy` is writable.
    let ok = unsafe {
        DuplicateHandle(
            GetCurrentProcess(),
            handle as Handle,
            GetCurrentProcess(),
            &mut copy,
            0,
            1,
            DUPLICATE_SAME_ACCESS,
        )
    };
    check(ok != 0, "a shared handle")?;
    owned(copy, "a shared handle")
}

/// The attributes of a new process, freed when dropped.
struct Attributes(Vec<u64>);

impl Attributes {
    fn new(count: u32) -> Result<Attributes> {
        let mut size = 0usize;
        // SAFETY: the first call only says how large the list is.
        unsafe { InitializeProcThreadAttributeList(std::ptr::null_mut(), count, 0, &mut size) };
        let mut list = vec![0u64; size.div_ceil(8).max(1)];
        // SAFETY: the buffer is at least as large as was asked, and aligned.
        let ok = unsafe {
            InitializeProcThreadAttributeList(list.as_mut_ptr().cast(), count, 0, &mut size)
        };
        check(ok != 0, "the attribute list")?;
        Ok(Attributes(list))
    }

    /// Adds an attribute. The list keeps the pointer: `value` must outlive it.
    fn set<T: ?Sized>(&mut self, attribute: usize, value: &T, what: &str) -> Result<()> {
        // SAFETY: the list is initialised and `value` is readable for its size; the caller
        // keeps it until the process has been made.
        let ok = unsafe {
            UpdateProcThreadAttribute(
                self.0.as_mut_ptr().cast(),
                0,
                attribute,
                std::ptr::from_ref(value).cast(),
                std::mem::size_of_val(value),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        };
        check(ok != 0, what)
    }
}

impl Drop for Attributes {
    fn drop(&mut self) {
        // SAFETY: the list was initialised in `new`.
        unsafe { DeleteProcThreadAttributeList(self.0.as_mut_ptr().cast()) };
    }
}

/// Starts `spawn.program` in the container, or fails: it is never started outside it.
pub(super) fn spawn(spawn: Spawn) -> Result<Started> {
    // One at a time: while the child's ends and the shared copies are inheritable, no other
    // contained start may pick them up.
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE
        .lock()
        .map_err(|_| Error::other("AppContainer: a start failed"))?;

    let sid = appcontainer::sid()?;
    appcontainer::let_draw(sid);
    // A file the user may not change the access of is read through the system's own entry.
    let _ = appcontainer::let_read(spawn.program, sid);
    if !spawn.plugin.as_os_str().is_empty() {
        let _ = appcontainer::let_read(spawn.plugin, sid);
    }

    let (child_input, input) = pipe(true)?;
    let (output, child_output) = pipe(false)?;
    let null = wide("NUL");
    // SAFETY: `null` is NUL-terminated and lives for the call.
    let nothing = unsafe {
        CreateFileW(
            null.as_ptr(),
            GENERIC_WRITE,
            SHARE_READ_WRITE,
            std::ptr::null(),
            OPEN_EXISTING,
            0,
            std::ptr::null_mut(),
        )
    };
    let nothing = owned(nothing, "the null device")?;
    inheritable(nothing.as_raw_handle())?;

    let mut args = spawn.args;
    let mut shared = Vec::new();
    for &(at, handle) in spawn.shared {
        let copy = copy_for_child(handle)?;
        if let Some(arg) = args.get_mut(at) {
            *arg = format!("handle:{}", copy.as_raw_handle() as usize).into();
        }
        shared.push(copy);
    }
    let mut command_line = Vec::new();
    let program: Vec<u16> = spawn.program.as_os_str().encode_wide().collect();
    cmdline::push(&mut command_line, &program);
    for arg in &args {
        cmdline::push(&mut command_line, &arg.encode_wide().collect::<Vec<_>>());
    }
    command_line.push(0);

    let mut handles = vec![
        child_input.as_raw_handle(),
        child_output.as_raw_handle(),
        nothing.as_raw_handle(),
    ];
    handles.extend(shared.iter().map(AsRawHandle::as_raw_handle));
    let capabilities = SecurityCapabilities {
        container: sid,
        capabilities: std::ptr::null(),
        count: 0,
        reserved: 0,
    };
    let no_children = CHILD_PROCESS_RESTRICTED;
    let mut attributes = Attributes::new(3)?;
    attributes.set(
        ATTRIBUTE_SECURITY_CAPABILITIES,
        &capabilities,
        "the container",
    )?;
    attributes.set(ATTRIBUTE_HANDLE_LIST, handles.as_slice(), "the handle list")?;
    attributes.set(
        ATTRIBUTE_CHILD_PROCESS_POLICY,
        &no_children,
        "no child processes",
    )?;

    // The container may not read the folder Pro Wave happens to be in.
    let mut directory = [0u16; 260];
    // SAFETY: the buffer and its length in characters.
    let length = unsafe { GetSystemDirectoryW(directory.as_mut_ptr(), 260) };
    check(length > 0 && length < 260, "the system folder")?;

    // SAFETY: all-zero is a valid `StartupInfo` (null pointers and handles).
    let mut startup: StartupInfo = unsafe { std::mem::zeroed() };
    startup.size = std::mem::size_of::<StartupInfo>() as u32;
    startup.flags = USE_STD_HANDLES;
    startup.input = child_input.as_raw_handle();
    startup.output = child_output.as_raw_handle();
    startup.error = nothing.as_raw_handle();
    startup.attributes = attributes.0.as_mut_ptr().cast();
    // SAFETY: as above.
    let mut information: ProcessInformation = unsafe { std::mem::zeroed() };
    let application = wide(spawn.program);
    // SAFETY: every string is NUL-terminated (the command line writable, as the call asks),
    // and the structures, the attribute values and the inherited handles live until it
    // returns.
    let ok = unsafe {
        CreateProcessW(
            application.as_ptr(),
            command_line.as_mut_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            1,
            EXTENDED_STARTUPINFO_PRESENT | DETACHED_PROCESS,
            std::ptr::null(),
            directory.as_ptr(),
            &startup,
            &mut information,
        )
    };
    check(ok != 0, "starting the process")?;
    drop(owned(information.thread, "the new thread")?);
    let process = owned(information.process, "the new process")?;
    // SAFETY: each handle is owned here and given to the `File` that now closes it.
    let (input, output) = unsafe {
        (
            File::from_raw_handle(input.into_raw_handle()),
            File::from_raw_handle(output.into_raw_handle()),
        )
    };
    Ok(Started {
        process: Process::Contained(Contained(process)),
        input: Box::new(input),
        output: Box::new(output),
    })
}
