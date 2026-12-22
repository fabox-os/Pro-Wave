//! Windows: the process puts itself in a job that may hold no other process (so it cannot start
//! programs), ends with it, shows no crash dialog, and may not change the desktop or end the
//! session. In strict mode the parent has started it inside an AppContainer too (a process
//! cannot put itself in one), which is checked here.

use std::ffi::c_void;

type Handle = *mut c_void;

const BASIC_UI_RESTRICTIONS: i32 = 4;
const EXTENDED_LIMIT_INFORMATION: i32 = 9;
const LIMIT_ACTIVE_PROCESS: u32 = 0x0000_0008;
const LIMIT_DIE_ON_UNHANDLED_EXCEPTION: u32 = 0x0000_0400;
const LIMIT_KILL_ON_JOB_CLOSE: u32 = 0x0000_2000;
const UI_SYSTEMPARAMETERS: u32 = 0x0008;
const UI_DISPLAYSETTINGS: u32 = 0x0010;
const UI_DESKTOP: u32 = 0x0040;
const UI_EXITWINDOWS: u32 = 0x0080;
const SEM_FAILCRITICALERRORS: u32 = 0x0001;
const SEM_NOGPFAULTERRORBOX: u32 = 0x0002;

#[repr(C)]
#[derive(Default)]
struct BasicLimits {
    per_process_user_time: i64,
    per_job_user_time: i64,
    flags: u32,
    min_working_set: usize,
    max_working_set: usize,
    active_processes: u32,
    affinity: usize,
    priority_class: u32,
    scheduling_class: u32,
}

#[repr(C)]
#[derive(Default)]
struct ExtendedLimits {
    basic: BasicLimits,
    io_counters: [u64; 6],
    process_memory: usize,
    job_memory: usize,
    peak_process_memory: usize,
    peak_job_memory: usize,
}

#[link(name = "kernel32")]
extern "system" {
    fn CreateJobObjectW(attributes: *const c_void, name: *const u16) -> Handle;
    fn SetInformationJobObject(job: Handle, class: i32, info: *const c_void, length: u32) -> i32;
    fn AssignProcessToJobObject(job: Handle, process: Handle) -> i32;
    fn GetCurrentProcess() -> Handle;
    fn SetErrorMode(mode: u32) -> u32;
    fn CloseHandle(handle: Handle) -> i32;
}

/// Strict mode asks for the AppContainer; the job is added either way. (Inside a container the
/// parent has already refused the process new processes, job or no job.)
pub(super) fn apply(strict: bool) -> Result<(), String> {
    if strict && !super::super::appcontainer::inside() {
        limit_to_a_job();
        return Err("the process was not started in an AppContainer".to_string());
    }
    if limit_to_a_job() || strict {
        Ok(())
    } else {
        Err(format!("job object: {}", std::io::Error::last_os_error()))
    }
}

/// Puts the process in a job of its own. Windows refuses a job with desktop limits to a
/// process that is already in a job (as under a launcher or a CI runner): the limit on the
/// number of processes is what counts, so it is then taken without them.
fn limit_to_a_job() -> bool {
    // SAFETY: a documented mode word for the calling process.
    unsafe { SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX) };
    join_a_job(true) || join_a_job(false)
}

fn join_a_job(desktop_limits: bool) -> bool {
    let limits = ExtendedLimits {
        basic: BasicLimits {
            flags: LIMIT_ACTIVE_PROCESS
                | LIMIT_DIE_ON_UNHANDLED_EXCEPTION
                | LIMIT_KILL_ON_JOB_CLOSE,
            active_processes: 1,
            ..BasicLimits::default()
        },
        ..ExtendedLimits::default()
    };
    let ui: u32 = UI_SYSTEMPARAMETERS | UI_DISPLAYSETTINGS | UI_DESKTOP | UI_EXITWINDOWS;
    // SAFETY: the structures match the kernel's layouts, live for each call and are copied by
    // it. The job handle is kept open for the life of the process, which closes it by ending.
    unsafe {
        let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
        if job.is_null() {
            return false;
        }
        let limited = SetInformationJobObject(
            job,
            EXTENDED_LIMIT_INFORMATION,
            std::ptr::from_ref(&limits).cast(),
            std::mem::size_of::<ExtendedLimits>() as u32,
        ) != 0;
        if desktop_limits {
            SetInformationJobObject(
                job,
                BASIC_UI_RESTRICTIONS,
                std::ptr::from_ref(&ui).cast(),
                std::mem::size_of::<u32>() as u32,
            );
        }
        if !limited || AssignProcessToJobObject(job, GetCurrentProcess()) == 0 {
            CloseHandle(job);
            return false;
        }
        true
    }
}
