//! Downloading a release file, checking it, and getting it ready to take the program's place.
use super::release::{agent, current_target, folder_is_writable, Asset, Release, MAX_DOWNLOAD};
use super::{Kind, Target};
use sha2::{Digest, Sha256};
use std::ffi::OsString;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

/// Download progress, shared with the window.
#[derive(Default)]
pub struct Progress {
    pub done: AtomicU64,
    pub total: AtomicU64,
    /// 0 downloading, 1 checking the file, 2 installing.
    pub step: AtomicU64,
}

pub(crate) fn download(asset: &Asset, to: &Path, progress: &Progress) -> Result<String, String> {
    let mut response = agent(Duration::from_secs(300))
        .get(&asset.url)
        .call()
        .map_err(|e| e.to_string())?;
    progress.total.store(asset.size, Ordering::Relaxed);
    let mut reader = response
        .body_mut()
        .with_config()
        .limit(MAX_DOWNLOAD)
        .reader();
    let mut file = std::fs::File::create(to).map_err(|e| format!("{}: {e}", to.display()))?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = reader.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
        file.write_all(&buf[..n])
            .map_err(|e| format!("{}: {e}", to.display()))?;
        progress.done.fetch_add(n as u64, Ordering::Relaxed);
    }
    file.flush().map_err(|e| e.to_string())?;
    Ok(hex(&hasher.finalize()))
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

// ------------------------------------------------------------------ installing

/// Unpacks the program from the release zip into `dest`: the entry called `name`, or ending
/// in `/name`.
pub(crate) fn unpack_file(zip_path: &Path, name: &str, dest: &Path) -> Result<(), String> {
    let file = std::fs::File::open(zip_path).map_err(|e| e.to_string())?;
    let mut zip = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;
    let suffix = format!("/{name}");
    let index = (0..zip.len())
        .find(|&i| {
            zip.by_index(i).is_ok_and(|f| {
                let entry = f.name().map(|n| n.replace('\\', "/")).unwrap_or_default();
                entry == name || entry.ends_with(&suffix)
            })
        })
        .ok_or_else(|| format!("the update does not contain {name}"))?;
    let mut entry = zip.by_index(index).map_err(|e| e.to_string())?;
    if entry.size() > MAX_DOWNLOAD {
        return Err("the program in the update is too big".into());
    }
    copy_program(&mut entry, dest)
}

/// Unpacks `prowave.exe` from the release zip into `dest`.
pub fn unpack_exe(zip_path: &Path, dest: &Path) -> Result<(), String> {
    unpack_file(zip_path, "prowave.exe", dest)
}

/// Writes a program from `from` to `dest`, refusing one that is cut short.
pub(crate) fn copy_program(from: &mut dyn Read, dest: &Path) -> Result<(), String> {
    let mut out = std::fs::File::create(dest).map_err(|e| format!("{}: {e}", dest.display()))?;
    let copied = std::io::copy(&mut from.take(MAX_DOWNLOAD), &mut out)
        .map_err(|e| format!("{}: {e}", dest.display()))?;
    out.flush().map_err(|e| e.to_string())?;
    // A real Pro Wave is megabytes; this catches a truncated or empty file.
    if copied < 1_000_000 {
        let _ = std::fs::remove_file(dest);
        return Err("the program in the update is too small".into());
    }
    Ok(())
}

/// Unpacks the Linux program `prowave-linux-x86_64/prowave` from the release tarball.
pub fn unpack_from_tarball(tarball: &Path, dest: &Path) -> Result<(), String> {
    let file = std::fs::File::open(tarball).map_err(|e| e.to_string())?;
    let mut archive = tar::Archive::new(flate2::read::GzDecoder::new(file));
    for entry in archive.entries().map_err(|e| e.to_string())? {
        let mut entry = entry.map_err(|e| e.to_string())?;
        let is_program = entry
            .path()
            .map_err(|e| e.to_string())?
            .to_string_lossy()
            .replace('\\', "/")
            .trim_start_matches("./")
            == "prowave-linux-x86_64/prowave";
        if is_program && entry.header().entry_type().is_file() {
            return copy_program(&mut entry, dest);
        }
    }
    Err("the update does not contain the program".into())
}

/// Unpacks the macOS release zip and puts the `.app` it holds at `dest`.
pub fn unpack_app(zip_path: &Path, dest: &Path) -> Result<(), String> {
    let stage = with_suffix(dest, ".stage");
    let _ = remove_path(&stage);
    std::fs::create_dir_all(&stage).map_err(|e| format!("{}: {e}", stage.display()))?;
    let result = (|| {
        let file = std::fs::File::open(zip_path).map_err(|e| e.to_string())?;
        let mut zip = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;
        // Permissions and links inside the app are kept; names that point out of the folder
        // are refused by the zip library.
        zip.extract(&stage).map_err(|e| e.to_string())?;
        let app = std::fs::read_dir(&stage)
            .map_err(|e| e.to_string())?
            .filter_map(Result::ok)
            .map(|e| e.path())
            .find(|p| p.is_dir() && p.extension().is_some_and(|e| e == "app"))
            .ok_or_else(|| "the update does not contain the app".to_string())?;
        let program = app.join("Contents").join("MacOS").join("prowave");
        if !app.join("Contents").join("Info.plist").is_file() {
            return Err("the update does not contain a complete app".into());
        }
        let size = std::fs::metadata(&program).map_or(0, |m| m.len());
        if size < 1_000_000 {
            return Err("the program in the update is missing or too small".into());
        }
        let _ = remove_path(dest);
        std::fs::rename(&app, dest).map_err(|e| format!("{}: {e}", dest.display()))
    })();
    let _ = remove_path(&stage);
    result
}

/// Lets the file be run.
pub(crate) fn make_executable(path: &Path) -> Result<(), String> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755))
            .map_err(|e| format!("{}: {e}", path.display()))?;
    }
    #[cfg(not(unix))]
    let _ = path;
    Ok(())
}

/// Deletes a file or a folder.
pub(crate) fn remove_path(path: &Path) -> std::io::Result<()> {
    match std::fs::symlink_metadata(path) {
        Ok(m) if m.is_dir() => std::fs::remove_dir_all(path),
        Ok(_) => std::fs::remove_file(path),
        Err(e) => Err(e),
    }
}

/// Renames `from` to `to`, trying again briefly: Windows antivirus and SmartScreen can hold a
/// file for a moment after it was written or closed.
pub(crate) fn rename_with_retry(from: &Path, to: &Path) -> std::io::Result<()> {
    let mut last = None;
    for attempt in 0..5 {
        match std::fs::rename(from, to) {
            Ok(()) => return Ok(()),
            Err(e) => {
                last = Some(e);
                if attempt < 4 {
                    std::thread::sleep(Duration::from_millis(100));
                }
            }
        }
    }
    match last {
        Some(e) => Err(e),
        None => Err(std::io::Error::other("rename failed")),
    }
}

/// Swaps the new version in: the current one is renamed to `old`, then the new one takes its
/// name. If the second rename fails, the first is undone, so there is always a program.
pub fn swap_in(current: &Path, new: &Path, old: &Path) -> Result<(), String> {
    let _ = remove_path(old);
    rename_with_retry(current, old).map_err(|e| format!("{}: {e}", current.display()))?;
    if let Err(e) = rename_with_retry(new, current) {
        let undo = rename_with_retry(old, current);
        return Err(match undo {
            Ok(()) => format!("{}: {e}", current.display()),
            Err(u) => format!(
                "{}: {e} (and the old program is at {}: {u})",
                current.display(),
                old.display()
            ),
        });
    }
    Ok(())
}

/// Makes sure a program is in place after a failed swap: if the swap was cut short between its
/// two renames, the old version is put back.
pub(crate) fn ensure_program(target: &Target) -> Result<(), String> {
    if target.path.exists() {
        return Ok(());
    }
    let old = with_suffix(&target.path, ".old");
    if !old.exists() {
        return Ok(());
    }
    rename_with_retry(&old, &target.path).map_err(|e| format!("{}: {e}", target.path.display()))
}

/// `prowave.exe` becomes `prowave.exe.new` and so on.
pub(crate) fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(suffix);
    PathBuf::from(name)
}

/// What is ready after the download.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Staged {
    /// The new version is ready; the helper puts it in place once Pro Wave has closed.
    Ready(Plan),
    /// The file was downloaded and checked but must be installed by hand: this is the command.
    Saved { path: PathBuf, command: String },
}

/// What the helper does once Pro Wave has closed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    pub target: Target,
    /// The new version next to the current one (`….new`), or the package file.
    pub staged: PathBuf,
}

/// Downloads and checks `release` and gets it ready for this copy of Pro Wave.
pub(crate) fn stage(release: &Release, progress: &Progress) -> Result<Staged, String> {
    let target = current_target().ok_or_else(|| "this copy cannot be updated here".to_string())?;
    stage_for(release, progress, &target, &have_program)
}

/// Whether `name` is a program on the search path.
pub(crate) fn have_program(name: &str) -> bool {
    std::env::var_os("PATH")
        .is_some_and(|paths| std::env::split_paths(&paths).any(|dir| dir.join(name).is_file()))
}

/// [`stage`] for the copy described by `target`; `have` says which programs exist.
pub(crate) fn stage_for(
    release: &Release,
    progress: &Progress,
    target: &Target,
    have: &dyn Fn(&str) -> bool,
) -> Result<Staged, String> {
    let asset = release
        .asset
        .as_ref()
        .filter(|a| target.kind.matches(&a.name))
        .ok_or_else(|| "there is no file for this system".to_string())?;
    if asset.size > MAX_DOWNLOAD {
        return Err(format!("the update file is too big ({} bytes)", asset.size));
    }
    let expected = asset
        .sha256
        .as_deref()
        .ok_or_else(|| "GitHub has no checksum for this file".to_string())?;
    let path = &target.path;
    let new = with_suffix(path, ".new");
    let package = target.kind.is_package();
    if !package && !folder_is_writable(path) {
        return Err(format!("cannot write next to {}", path.display()));
    }
    // The AppImage is downloaded straight to its place beside the current one; the other
    // files are archives or packages that go to the temporary folder.
    let download_to = if target.kind == Kind::AppImage {
        new.clone()
    } else {
        std::env::temp_dir().join(format!("prowave-update-{}-{}", release.version, asset.name))
    };
    let result = (|| {
        let got = download(asset, &download_to, progress)?;
        progress.step.store(1, Ordering::Relaxed);
        if got != expected {
            return Err("the downloaded file does not match its checksum".to_string());
        }
        progress.step.store(2, Ordering::Relaxed);
        match target.kind {
            Kind::Windows => unpack_exe(&download_to, &new)?,
            Kind::Tarball => {
                unpack_from_tarball(&download_to, &new)?;
                make_executable(&new)?;
            }
            Kind::AppImage => {
                if std::fs::metadata(&new).map_or(0, |m| m.len()) < 1_000_000 {
                    return Err("the program in the update is too small".into());
                }
                make_executable(&new)?;
            }
            Kind::Mac => unpack_app(&download_to, &new)?,
            Kind::Deb | Kind::Rpm | Kind::Flatpak => {}
        }
        Ok(())
    })();
    if let Err(e) = result {
        let _ = remove_path(&download_to);
        let _ = remove_path(&new);
        return Err(e);
    }
    match target.kind {
        // A package is installed by the package manager, with the system's password prompt.
        Kind::Deb | Kind::Rpm if have("pkexec") => Ok(Staged::Ready(Plan {
            target: target.clone(),
            staged: download_to,
        })),
        Kind::Deb | Kind::Rpm | Kind::Flatpak => {
            let saved = save_download(&download_to)?;
            let command = manual_command(target.kind, &saved, have);
            Ok(Staged::Saved {
                path: saved,
                command,
            })
        }
        _ => {
            if download_to != new {
                let _ = remove_path(&download_to);
            }
            Ok(Staged::Ready(Plan {
                target: target.clone(),
                staged: new,
            }))
        }
    }
}

/// Moves a downloaded file to the user's Downloads folder.
pub(crate) fn save_download(file: &Path) -> Result<PathBuf, String> {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let dir = home
        .as_ref()
        .map(|h| h.join("Downloads"))
        .filter(|d| d.is_dir())
        .or(home)
        .ok_or_else(|| "no folder to save the update in".to_string())?;
    let dest = dir.join(file.file_name().ok_or("no file name")?);
    if std::fs::rename(file, &dest).is_err() {
        std::fs::copy(file, &dest).map_err(|e| format!("{}: {e}", dest.display()))?;
        let _ = std::fs::remove_file(file);
    }
    Ok(dest)
}

/// The command a package manager runs to install `file` (the part after `pkexec`).
pub fn package_command(kind: Kind, file: &Path, have: &dyn Fn(&str) -> bool) -> Vec<OsString> {
    let file = file.as_os_str().to_owned();
    let words = |w: &[&str]| w.iter().map(OsString::from).collect::<Vec<_>>();
    let mut command = match kind {
        Kind::Deb => words(&[
            "env",
            "DEBIAN_FRONTEND=noninteractive",
            "apt-get",
            "install",
            "-y",
        ]),
        Kind::Rpm if have("dnf") => words(&["dnf", "install", "-y"]),
        Kind::Rpm if have("zypper") => {
            words(&["zypper", "--non-interactive", "--no-gpg-checks", "install"])
        }
        Kind::Rpm => words(&["rpm", "-U", "--nosignature"]),
        _ => Vec::new(),
    };
    command.push(file);
    command
}

/// The command to show when the user has to install the downloaded file themselves.
pub fn manual_command(kind: Kind, file: &Path, have: &dyn Fn(&str) -> bool) -> String {
    let file = file.display();
    match kind {
        Kind::Deb => format!("sudo apt install \"{file}\""),
        Kind::Flatpak => format!("flatpak install --user --bundle \"{file}\""),
        _ => {
            let command = package_command(kind, Path::new(""), have);
            let words: Vec<String> = command
                .iter()
                .take(command.len() - 1)
                .map(|w| w.to_string_lossy().into_owned())
                .collect();
            format!("sudo {} \"{file}\"", words.join(" "))
        }
    }
}
