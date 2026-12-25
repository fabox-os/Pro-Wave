//! What happens once Pro Wave has closed: the helper that puts the update in place, the
//! leftovers of an update, and the files that remember what the user chose about updates.
use super::install::{
    ensure_program, have_program, manual_command, package_command, remove_path, swap_in,
    with_suffix, Plan,
};
use super::release::{detect, CHECK_EVERY_SECS};
use super::{config_file, Kind, Target};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Notes that an update was installed: the old version is kept for the first run of the new
/// one.
pub(crate) fn remember_update() {
    if cfg!(any(test, feature = "test-support")) {
        return;
    }
    if let Some(file) = config_file("update-installed") {
        if let Some(dir) = file.parent() {
            let _ = std::fs::create_dir_all(dir).and_then(|_| std::fs::write(file, b""));
        }
    }
}

/// Removes the leftovers of an update. `just_updated` is the first run of the new version: the
/// old one is kept until the new one has started once.
pub(crate) fn clean_up(target: &Target, just_updated: bool) {
    for suffix in [".new", ".stage"] {
        let _ = remove_path(&with_suffix(&target.path, suffix));
    }
    // An unpacked macOS update works in `<target>.new.stage`.
    let _ = remove_path(&with_suffix(&with_suffix(&target.path, ".new"), ".stage"));
    if !just_updated {
        let _ = remove_path(&with_suffix(&target.path, ".old"));
    }
}

/// The leftover of the previous update is deleted when the new version is used for the second
/// time (the first time after an update the old one is kept, in case the new one is bad).
pub fn clean_up_after_update() {
    let marker = config_file("update-installed");
    let just_updated = marker.as_ref().is_some_and(|m| m.exists());
    if just_updated {
        if let Some(marker) = marker {
            let _ = std::fs::remove_file(marker);
        }
    }
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let image = std::env::var_os("APPIMAGE").map(PathBuf::from);
    let Some(target) = detect(
        std::env::consts::OS,
        &exe,
        image.as_deref(),
        std::env::var_os("FLATPAK_ID").is_some(),
        None,
    ) else {
        return;
    };
    clean_up(&target, just_updated);
}

// ------------------------------------------------------------------ the helper

/// The word that starts the helper.
pub(crate) const HELPER_FLAG: &str = "--apply-update";

/// Starts Pro Wave again as its own helper, which puts the update in place once this program
/// has closed and then opens the new version. The caller closes this program.
pub(crate) fn launch_helper(plan: &Plan) -> Result<(), String> {
    // An AppImage's program lives in a mount that goes away when the AppImage closes, so the
    // new AppImage (which has the same helper in it) does the job instead.
    let exe = if plan.target.kind == Kind::AppImage {
        plan.staged.clone()
    } else {
        std::env::current_exe().map_err(|e| e.to_string())?
    };
    let mut command = std::process::Command::new(exe);
    command
        .arg(HELPER_FLAG)
        .arg(std::process::id().to_string())
        .arg(plan.target.kind.word())
        .arg(&plan.target.path)
        .arg(&plan.staged);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // No console window, and not tied to this program's.
        command.creation_flags(0x0000_0008 | 0x0800_0000);
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    command.spawn().map(|_| ()).map_err(|e| e.to_string())
}

/// The helper's job, from its command line.
#[derive(Debug, PartialEq, Eq)]
pub struct Job {
    pub wait_for: u32,
    pub plan: Plan,
}

/// `--apply-update <pid> <kind> <target> <staged>`.
pub fn parse_helper_args(args: &[OsString]) -> Option<Job> {
    let [flag, pid, kind, path, staged] = args else {
        return None;
    };
    if flag != HELPER_FLAG {
        return None;
    }
    let kind = Kind::from_word(kind.to_str()?)?;
    let target = PathBuf::from(path);
    let staged = PathBuf::from(staged);
    // Only the paths this program stages itself: an update is the program or folder with
    // `.new` on its name, and a package is a file in a temporary folder.
    if !target.is_absolute() || !staged.is_absolute() {
        return None;
    }
    if !kind.is_package() && staged != with_suffix(&target, ".new") {
        return None;
    }
    Some(Job {
        wait_for: pid.to_str()?.parse().ok()?,
        plan: Plan {
            target: Target::new(kind, target),
            staged,
        },
    })
}

/// Runs the helper if this program was started as one; true when it did (the caller exits).
pub fn run_helper_if_requested() -> bool {
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    let Some(job) = parse_helper_args(&args) else {
        return false;
    };
    wait_for_exit(job.wait_for);
    if let Err(e) = apply(&job.plan, &have_program) {
        // Put the old version back if the swap was cut short, then open it: it tells what
        // went wrong.
        let _ = ensure_program(&job.plan.target);
        if let Some(file) = config_file("update-error") {
            if let Some(dir) = file.parent() {
                let _ = std::fs::create_dir_all(dir).and_then(|_| std::fs::write(file, e));
            }
        }
    }
    open_again(&job.plan.target);
    true
}

/// Waits (at most half a minute) until the program with this process number has closed.
pub(crate) fn wait_for_exit(pid: u32) {
    use sysinfo::{Pid, ProcessesToUpdate, System};
    let pid = Pid::from_u32(pid);
    let mut system = System::new();
    for _ in 0..150 {
        system.refresh_processes(ProcessesToUpdate::Some(&[pid]), true);
        if system.process(pid).is_none() {
            return;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}

/// The error shown when a package manager could not install the update. The downloaded file is
/// kept so the user can install it themselves.
pub(crate) fn package_error(
    kind: Kind,
    staged: &Path,
    have: &dyn Fn(&str) -> bool,
    detail: &str,
) -> String {
    format!(
        "{detail}\nThe downloaded file is kept at {}.\nTo install it yourself, run: {}",
        staged.display(),
        manual_command(kind, staged, have)
    )
}

/// Runs the package manager as the administrator; a failure says why.
pub(crate) fn run_pkexec(command: &[OsString]) -> Result<(), String> {
    let output = std::process::Command::new("pkexec")
        .args(command)
        .output()
        .map_err(|e| format!("pkexec: {e}"))?;
    if output.status.success() {
        return Ok(());
    }
    // 126 and 127: the password prompt was dismissed or not allowed.
    Err(match output.status.code() {
        Some(126 | 127) => "the installation was not allowed".to_string(),
        _ => String::from_utf8_lossy(&output.stderr)
            .lines()
            .rev()
            .find(|l| !l.trim().is_empty())
            .unwrap_or("the package manager failed")
            .to_string(),
    })
}

/// Puts the update in place. Files and folders are swapped; packages are installed by the
/// package manager.
pub fn apply(plan: &Plan, have: &dyn Fn(&str) -> bool) -> Result<(), String> {
    apply_with(plan, have, &run_pkexec)
}

pub(crate) fn apply_with(
    plan: &Plan,
    have: &dyn Fn(&str) -> bool,
    run: &dyn Fn(&[OsString]) -> Result<(), String>,
) -> Result<(), String> {
    let (path, staged) = (&plan.target.path, &plan.staged);
    match plan.target.kind {
        Kind::Deb | Kind::Rpm | Kind::Flatpak => {
            let command = package_command(plan.target.kind, staged, have);
            // The file stays where it is if the package manager fails, so it can be installed
            // by hand; the error says where it is and what to run.
            run(&command).map_err(|e| package_error(plan.target.kind, staged, have, &e))?;
            let _ = std::fs::remove_file(staged);
            remember_update();
            Ok(())
        }
        _ => {
            swap_in(path, staged, &with_suffix(path, ".old"))?;
            remember_update();
            Ok(())
        }
    }
}

/// Opens Pro Wave again (the new version after an update, the old one if it failed).
pub(crate) fn open_again(target: &Target) {
    let mut command = match target.kind {
        Kind::Mac => {
            let mut c = std::process::Command::new("open");
            c.arg("-n").arg(&target.path);
            c
        }
        Kind::AppImage => {
            let mut c = std::process::Command::new(&target.path);
            // The new AppImage sets these up for itself.
            for var in ["APPDIR", "APPIMAGE", "ARGV0", "OWD"] {
                c.env_remove(var);
            }
            c
        }
        _ => std::process::Command::new(&target.path),
    };
    let _ = command.spawn();
}

/// The error the helper left, if it could not install the update (read once).
pub(crate) fn take_helper_error() -> Option<String> {
    let file = config_file("update-error")?;
    let text = std::fs::read_to_string(&file).ok()?;
    let _ = std::fs::remove_file(file);
    (!text.trim().is_empty()).then_some(text)
}

pub(crate) fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// Whether the program looks for updates by itself (Help > Check for Updates Automatically).
pub fn auto_enabled() -> bool {
    config_file("updates-off").is_none_or(|f| !f.exists())
}

pub(crate) fn skipped_version() -> Option<String> {
    let text = std::fs::read_to_string(config_file("update-skipped")?).ok()?;
    Some(text.trim().to_string())
}

pub(crate) fn skip_version(version: &str) {
    if let Some(file) = config_file("update-skipped") {
        if let Some(dir) = file.parent() {
            let _ = std::fs::create_dir_all(dir).and_then(|_| std::fs::write(file, version));
        }
    }
}

/// True when the last automatic check was long enough ago; remembers this one.
pub(crate) fn due_for_automatic_check() -> bool {
    let Some(file) = config_file("update-checked") else {
        return true;
    };
    let last: u64 = std::fs::read_to_string(&file)
        .ok()
        .and_then(|t| t.trim().parse().ok())
        .unwrap_or(0);
    let now = unix_now();
    if now.saturating_sub(last) < CHECK_EVERY_SECS {
        return false;
    }
    if let Some(dir) = file.parent() {
        let _ = std::fs::create_dir_all(dir).and_then(|_| std::fs::write(&file, now.to_string()));
    }
    true
}
