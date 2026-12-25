//! macOS: a seatbelt profile (`sandbox_init`, deprecated but still what the system offers a
//! process that restricts itself).

use std::ffi::{c_char, c_int, CStr, CString};

extern "C" {
    fn sandbox_init(profile: *const c_char, flags: u64, error: *mut *mut c_char) -> c_int;
    fn sandbox_free_error(error: *mut c_char);
}

/// Everything is allowed but starting programs, writing where programs are started from at
/// login or where keys are kept, and, when strict, the network.
fn profile(home: &str, strict: bool) -> String {
    let home = home.replace(['\\', '"'], "");
    let network = if strict {
        "(deny network*)\n(allow network* (local unix-socket))\n(allow network* (remote unix-socket))\n"
    } else {
        ""
    };
    format!(
        r#"(version 1)
(allow default)
(deny process-exec*)
{network}(deny file-write*
  (subpath "/System")
  (subpath "/Library/LaunchAgents")
  (subpath "/Library/LaunchDaemons")
  (subpath "{home}/Library/LaunchAgents")
  (subpath "{home}/.ssh"))
"#
    )
}

pub(super) fn apply(strict: bool) -> Result<(), String> {
    let home = std::env::var("HOME").unwrap_or_else(|_| "/var/empty".into());
    let profile = CString::new(profile(&home, strict)).map_err(|e| e.to_string())?;
    let mut error: *mut c_char = std::ptr::null_mut();
    // SAFETY: `profile` is NUL-terminated and lives for the call; `error` is writable and, when
    // the call fails, is a string the system allocated that is freed with its own function.
    unsafe {
        let done = sandbox_init(profile.as_ptr(), 0, &mut error) == 0;
        let why = if error.is_null() {
            String::new()
        } else {
            let why = CStr::from_ptr(error).to_string_lossy().into_owned();
            sandbox_free_error(error);
            why
        };
        done.then_some(())
            .ok_or_else(|| format!("sandbox_init: {why}"))
    }
}
