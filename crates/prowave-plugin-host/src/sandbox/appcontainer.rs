//! Windows: the AppContainer a plug-in's process is started in, in strict mode (`contained.rs`
//! starts it). The container has no capabilities: the network is closed to it, loopback
//! included, and of the user's files it may open only those whose access list names it. Pro
//! Wave adds read and execute for the program and for the plug-in's own file or folder. Presets,
//! samples and licence files elsewhere in the user's folders stay closed to it, which is why
//! this is not the default.

use std::ffi::c_void;
use std::io::{Error, Result};
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use std::sync::OnceLock;

type Handle = *mut c_void;
/// A security identifier, kept as a number to be shared between threads.
pub(super) type Sid = *mut c_void;

const NAME: &str = "ProWave.PluginHost";
/// `HRESULT_FROM_WIN32(ERROR_ALREADY_EXISTS)`.
const ALREADY_EXISTS: i32 = 0x8007_00B7_u32 as i32;
const FILE_OBJECT: i32 = 1;
const WINDOW_OBJECT: i32 = 7;
const DACL: u32 = 4;
const GRANT: i32 = 1;
const TRUSTEE_IS_SID: i32 = 0;
const INHERIT_TO_CHILDREN: u32 = 3;
/// `FILE_GENERIC_READ | FILE_GENERIC_EXECUTE`.
const READ_AND_RUN: u32 = 0x0012_00A9;
/// What it takes to put a window on a desktop: the window station's attributes, atoms and
/// desktop list, and the desktop's objects, windows and menus (with `READ_CONTROL`).
const WINDOW_STATION_USE: u32 = 0x0002_0123;
const DESKTOP_USE: u32 = 0x0002_0087;
const TOKEN_QUERY: u32 = 8;
const TOKEN_IS_APP_CONTAINER: i32 = 29;

#[repr(C)]
struct Trustee {
    multiple: *mut c_void,
    operation: i32,
    form: i32,
    kind: i32,
    name: Sid,
}

#[repr(C)]
struct ExplicitAccess {
    permissions: u32,
    mode: i32,
    inheritance: u32,
    trustee: Trustee,
}

type CreateProfile = unsafe extern "system" fn(
    *const u16,
    *const u16,
    *const u16,
    *const c_void,
    u32,
    *mut Sid,
) -> i32;
type DeriveSid = unsafe extern "system" fn(*const u16, *mut Sid) -> i32;

#[link(name = "kernel32")]
extern "system" {
    fn LoadLibraryW(name: *const u16) -> Handle;
    fn GetProcAddress(module: Handle, name: *const u8) -> *mut c_void;
    fn LocalFree(memory: *mut c_void) -> *mut c_void;
    fn GetCurrentProcess() -> Handle;
    fn GetCurrentThreadId() -> u32;
    fn CloseHandle(handle: Handle) -> i32;
}

#[link(name = "user32")]
extern "system" {
    fn GetProcessWindowStation() -> Handle;
    fn GetThreadDesktop(thread: u32) -> Handle;
}

#[link(name = "advapi32")]
extern "system" {
    fn GetNamedSecurityInfoW(
        name: *const u16,
        kind: i32,
        information: u32,
        owner: *mut Sid,
        group: *mut Sid,
        dacl: *mut *mut c_void,
        sacl: *mut *mut c_void,
        descriptor: *mut *mut c_void,
    ) -> u32;
    fn SetNamedSecurityInfoW(
        name: *const u16,
        kind: i32,
        information: u32,
        owner: Sid,
        group: Sid,
        dacl: *const c_void,
        sacl: *const c_void,
    ) -> u32;
    fn GetSecurityInfo(
        object: Handle,
        kind: i32,
        information: u32,
        owner: *mut Sid,
        group: *mut Sid,
        dacl: *mut *mut c_void,
        sacl: *mut *mut c_void,
        descriptor: *mut *mut c_void,
    ) -> u32;
    fn SetSecurityInfo(
        object: Handle,
        kind: i32,
        information: u32,
        owner: Sid,
        group: Sid,
        dacl: *const c_void,
        sacl: *const c_void,
    ) -> u32;
    fn SetEntriesInAclW(
        count: u32,
        entries: *const ExplicitAccess,
        old: *const c_void,
        new: *mut *mut c_void,
    ) -> u32;
    fn OpenProcessToken(process: Handle, access: u32, token: *mut Handle) -> i32;
    fn GetTokenInformation(
        token: Handle,
        class: i32,
        information: *mut c_void,
        length: u32,
        needed: *mut u32,
    ) -> i32;
}

pub(super) fn wide(text: impl AsRef<std::ffi::OsStr>) -> Vec<u16> {
    text.as_ref()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

/// The container's identifier, making its profile the first time. Looked up at run time:
/// `userenv.dll` has these from Windows 8 on, and Wine's has none.
pub(super) fn sid() -> Result<Sid> {
    static SID: OnceLock<std::result::Result<usize, String>> = OnceLock::new();
    SID.get_or_init(make_profile)
        .clone()
        .map(|sid| sid as Sid)
        .map_err(Error::other)
}

fn make_profile() -> std::result::Result<usize, String> {
    let name = wide(NAME);
    let title = wide("Pro Wave plug-ins");
    // SAFETY: NUL-terminated names that live for each call. The functions are looked up by
    // their documented names and called with their documented signatures. The identifier they
    // return is kept for the life of the process.
    unsafe {
        let userenv = LoadLibraryW(wide("userenv.dll").as_ptr());
        let create = GetProcAddress(userenv, c"CreateAppContainerProfile".as_ptr().cast());
        let derive = GetProcAddress(
            userenv,
            c"DeriveAppContainerSidFromAppContainerName".as_ptr().cast(),
        );
        if create.is_null() || derive.is_null() {
            return Err("AppContainers are not available on this system".to_string());
        }
        let create: CreateProfile = std::mem::transmute(create);
        let derive: DeriveSid = std::mem::transmute(derive);
        let mut sid: Sid = std::ptr::null_mut();
        let mut result = create(
            name.as_ptr(),
            title.as_ptr(),
            title.as_ptr(),
            std::ptr::null(),
            0,
            &mut sid,
        );
        if result == ALREADY_EXISTS {
            result = derive(name.as_ptr(), &mut sid);
        }
        if result < 0 || sid.is_null() {
            return Err(format!("no AppContainer profile (HRESULT {result:#010x})"));
        }
        Ok(sid as usize)
    }
}

fn entry(sid: Sid, permissions: u32, inheritance: u32) -> ExplicitAccess {
    ExplicitAccess {
        permissions,
        mode: GRANT,
        inheritance,
        trustee: Trustee {
            multiple: std::ptr::null_mut(),
            operation: 0,
            form: TRUSTEE_IS_SID,
            kind: 0,
            name: sid,
        },
    }
}

/// Lets the container read and run the file or folder at `path` (and what a folder holds).
/// Where the user may not change its access list (Program Files), the system's own entry for
/// all containers is what lets it in, so a failure here is told only for the record.
pub(super) fn let_read(path: &Path, sid: Sid) -> Result<()> {
    let name = wide(path);
    let inheritance = if path.is_dir() {
        INHERIT_TO_CHILDREN
    } else {
        0
    };
    let access = entry(sid, READ_AND_RUN, inheritance);
    let (mut old, mut descriptor, mut new) = (
        std::ptr::null_mut(),
        std::ptr::null_mut(),
        std::ptr::null_mut(),
    );
    // SAFETY: `name` is NUL-terminated; the out pointers are writable; `old` points into
    // `descriptor`, which is freed after the new list made from it has been set.
    unsafe {
        let mut code = GetNamedSecurityInfoW(
            name.as_ptr(),
            FILE_OBJECT,
            DACL,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &mut old,
            std::ptr::null_mut(),
            &mut descriptor,
        );
        if code == 0 {
            code = SetEntriesInAclW(1, &access, old, &mut new);
        }
        if code == 0 {
            code = SetNamedSecurityInfoW(
                name.as_ptr(),
                FILE_OBJECT,
                DACL,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                new,
                std::ptr::null(),
            );
        }
        LocalFree(new);
        LocalFree(descriptor);
        match code {
            0 => Ok(()),
            code => Err(Error::from_raw_os_error(code as i32)),
        }
    }
}

/// Lets the container put windows on the window station and desktop this process is on. The
/// ordinary interactive desktop already lets every container; a service's does not.
pub(super) fn let_draw(sid: Sid) {
    // SAFETY: both handles belong to the process and need no closing; each call gets writable
    // out pointers, and what the system allocates is freed.
    unsafe {
        let objects = [
            (GetProcessWindowStation(), WINDOW_STATION_USE),
            (GetThreadDesktop(GetCurrentThreadId()), DESKTOP_USE),
        ];
        for (object, permissions) in objects {
            let (mut old, mut descriptor, mut new) = (
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            );
            let read = GetSecurityInfo(
                object,
                WINDOW_OBJECT,
                DACL,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                &mut old,
                std::ptr::null_mut(),
                &mut descriptor,
            );
            let access = entry(sid, permissions, 0);
            if read == 0 && SetEntriesInAclW(1, &access, old, &mut new) == 0 {
                SetSecurityInfo(
                    object,
                    WINDOW_OBJECT,
                    DACL,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    new,
                    std::ptr::null(),
                );
            }
            LocalFree(new);
            LocalFree(descriptor);
        }
    }
}

/// Whether the calling process runs in an AppContainer.
pub(super) fn inside() -> bool {
    let mut token: Handle = std::ptr::null_mut();
    let (mut value, mut needed) = (0u32, 0u32);
    // SAFETY: the pseudo handle of this process; writable outputs of the sizes given; the
    // token opened is closed.
    unsafe {
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return false;
        }
        let read = GetTokenInformation(
            token,
            TOKEN_IS_APP_CONTAINER,
            std::ptr::from_mut(&mut value).cast(),
            4,
            &mut needed,
        );
        CloseHandle(token);
        read != 0 && value != 0
    }
}
