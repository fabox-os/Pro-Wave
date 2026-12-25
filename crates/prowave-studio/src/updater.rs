//! Updates: Pro Wave looks for a newer release on GitHub, tells the user, and can install it.
//!
//! * The check asks GitHub's public releases list for the newest release (one small request,
//!   on a background thread, nothing about the user is sent) and compares its version with
//!   the running one. It runs when the program starts, at most every six hours, unless the
//!   user turned it off in Help; Help > Check for Updates… always checks.
//! * Installing happens in two steps. First the new version is downloaded, checked against the
//!   SHA-256 that GitHub publishes for the release file, and made ready next to the current one
//!   (`….new`) while Pro Wave keeps running. Then, when the user says so, Pro Wave closes, and
//!   a helper (this same program started with `--apply-update`) waits until it has closed,
//!   swaps the new version in with two renames, and opens it. The old version stays as `….old`
//!   until the new one has been used once, so a bad update can be undone by hand, and the swap
//!   is undone by itself if it fails half way.
//! * Each kind of install gets the file made for it: the `.exe` zip on Windows, the `.app` zip on
//!   macOS, the AppImage, the tarball's program, and for `.deb` and `.rpm` installs that very
//!   package, installed with the system's package manager (the system asks for the password).
//!   A Flatpak bundle, and packages when the system cannot ask for a password, are downloaded
//!   and checked, and the command that installs them is shown.
//! * Folders the user cannot write to only get the notice and a button to the download page.
use std::path::PathBuf;

mod flow;
mod helper;
mod install;
mod release;
#[cfg(test)]
mod tests;

pub use flow::{clean_notes, progress_text, Stage, Updater};
pub use helper::{auto_enabled, clean_up_after_update, run_helper_if_requested};
pub use install::Progress;
pub use release::{Release, REPO};

/// The kinds of release file that can be installed from the program.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Windows,
    Mac,
    AppImage,
    Tarball,
    Deb,
    Rpm,
    Flatpak,
}

impl Kind {
    /// Whether `name` is the release file of this kind.
    pub fn matches(self, name: &str) -> bool {
        match self {
            Kind::Windows => name == "prowave-windows-x86_64.zip",
            Kind::Mac => name == "prowave-macos-universal.zip",
            Kind::AppImage => name.starts_with("Pro_Wave-") && name.ends_with("-x86_64.AppImage"),
            Kind::Tarball => name == "prowave-linux-x86_64.tar.gz",
            Kind::Deb => name.starts_with("prowave-studio_") && name.ends_with("_amd64.deb"),
            Kind::Rpm => name.starts_with("prowave-studio-") && name.ends_with(".x86_64.rpm"),
            Kind::Flatpak => {
                name.starts_with("prowave-studio-") && name.ends_with("-x86_64.flatpak")
            }
        }
    }

    /// A packaged install: a package manager owns the files.
    pub fn is_package(self) -> bool {
        matches!(self, Kind::Deb | Kind::Rpm | Kind::Flatpak)
    }

    /// The word the helper is told.
    pub fn word(self) -> &'static str {
        match self {
            Kind::Windows => "windows",
            Kind::Mac => "mac",
            Kind::AppImage => "appimage",
            Kind::Tarball => "tarball",
            Kind::Deb => "deb",
            Kind::Rpm => "rpm",
            Kind::Flatpak => "flatpak",
        }
    }

    pub fn from_word(word: &str) -> Option<Kind> {
        [
            Kind::Windows,
            Kind::Mac,
            Kind::AppImage,
            Kind::Tarball,
            Kind::Deb,
            Kind::Rpm,
            Kind::Flatpak,
        ]
        .into_iter()
        .find(|k| k.word() == word)
    }
}

/// What an update replaces: how this copy of Pro Wave was installed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    pub kind: Kind,
    /// The thing that is replaced or started again: the `.exe`, the `.app` folder, the AppImage,
    /// the program of the tarball, or, for packages, the program the package installed.
    pub path: PathBuf,
}

impl Target {
    pub fn new(kind: Kind, path: impl Into<PathBuf>) -> Self {
        Self {
            kind,
            path: path.into(),
        }
    }
}

// ------------------------------------------------------------------ settings

pub fn config_file(name: &str) -> Option<PathBuf> {
    crate::recent_files::config_dir().map(|d| d.join(name))
}

pub fn set_auto_enabled(on: bool) {
    // The tests of the menus must not change the settings of whoever runs them.
    if cfg!(any(test, feature = "test-support")) {
        return;
    }
    let Some(file) = config_file("updates-off") else {
        return;
    };
    if on {
        let _ = std::fs::remove_file(file);
    } else if let Some(dir) = file.parent() {
        let _ = std::fs::create_dir_all(dir).and_then(|_| std::fs::write(file, b""));
    }
}
