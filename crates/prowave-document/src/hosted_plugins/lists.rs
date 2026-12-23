//! What the scan leaves alone and how long it waits for one file.
//!
//! Three small files in the configuration folder, all of which the user may edit:
//!
//! - `plugin-scan.txt`: `timeout_seconds=5`, how long one file may take to list its plug-ins.
//! - `plugin-blocked.txt`: one plug-in a line (its file's path or name, its id or its name);
//!   what is named there is neither scanned nor loaded. `#` starts a comment line.
//! - `quarantine.json`: the files that crashed or ran out of time when scanned, and how often.
//!   One that failed more than [`QUARANTINE_AFTER`] times is not scanned again until it is
//!   allowed in the Plug-in Manager (or its line is taken out).
//!
//! The files are untrusted: they are read up to a size, and what does not parse is left out.
use prowave_plugin_host::PluginInfo;
use serde::{Deserialize, Serialize};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Duration;

pub const DEFAULT_TIMEOUT_SECONDS: u32 = 5;
/// The least and most the time limit can be set to, in seconds.
pub const MIN_TIMEOUT_SECONDS: u32 = 1;
pub const MAX_TIMEOUT_SECONDS: u32 = 120;
/// How many failed scans a file is forgiven.
pub const QUARANTINE_AFTER: u32 = 3;

const SETTINGS_FILE: &str = "plugin-scan.txt";
const BLOCKED_FILE: &str = "plugin-blocked.txt";
const QUARANTINE_FILE: &str = "quarantine.json";
/// The most of one of these files that is read.
const MAX_FILE: u64 = 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Reason {
    /// The scanning process ended before it listed the file (a crash, or the file is no
    /// plug-in).
    Failed,
    TimedOut,
}

/// A file that did not list, and how often.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Failure {
    pub path: PathBuf,
    pub reason: Reason,
    pub failures: u32,
}

impl Failure {
    pub fn quarantined(&self) -> bool {
        self.failures > QUARANTINE_AFTER
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Lists {
    timeout_seconds: u32,
    /// The lines of the blocked list as written, comments included.
    blocked: Vec<String>,
    pub failures: Vec<Failure>,
    /// Where the files are; `None` keeps everything in memory (tests, no home folder).
    folder: Option<PathBuf>,
}

impl Default for Lists {
    fn default() -> Self {
        Self {
            timeout_seconds: DEFAULT_TIMEOUT_SECONDS,
            blocked: Vec::new(),
            failures: Vec::new(),
            folder: None,
        }
    }
}

fn read(folder: &Path, name: &str) -> Option<String> {
    let file = std::fs::File::open(folder.join(name)).ok()?;
    let mut text = String::new();
    file.take(MAX_FILE).read_to_string(&mut text).ok()?;
    Some(text)
}

impl Lists {
    /// The lists as the files in `folder` have them now.
    pub fn load(folder: Option<PathBuf>) -> Self {
        let mut lists = Self {
            folder,
            ..Self::default()
        };
        let Some(folder) = lists.folder.clone() else {
            return lists;
        };
        if let Some(seconds) = read(&folder, SETTINGS_FILE).and_then(|text| {
            text.lines().find_map(|line| {
                let (key, value) = line.split_once('=')?;
                (key.trim() == "timeout_seconds").then(|| value.trim().parse::<u32>().ok())?
            })
        }) {
            lists.timeout_seconds = seconds.clamp(MIN_TIMEOUT_SECONDS, MAX_TIMEOUT_SECONDS);
        }
        if let Some(text) = read(&folder, BLOCKED_FILE) {
            lists.blocked = text.lines().map(str::to_string).collect();
        }
        if let Some(text) = read(&folder, QUARANTINE_FILE) {
            lists.failures = serde_json::from_str(&text).unwrap_or_default();
        }
        lists
    }

    fn write(&self, name: &str, text: &str) {
        let Some(folder) = &self.folder else {
            return;
        };
        let written =
            std::fs::create_dir_all(folder).and_then(|()| std::fs::write(folder.join(name), text));
        if let Err(error) = written {
            tracing::warn!(file = name, %error, "not saved");
        }
    }

    /// Where the blocked list is, for the user to edit.
    pub fn blocked_file(&self) -> Option<PathBuf> {
        Some(self.folder.as_ref()?.join(BLOCKED_FILE))
    }

    pub fn timeout_seconds(&self) -> u32 {
        self.timeout_seconds
    }

    pub fn timeout(&self) -> Duration {
        Duration::from_secs(u64::from(self.timeout_seconds))
    }

    pub fn set_timeout_seconds(&mut self, seconds: u32) {
        self.timeout_seconds = seconds.clamp(MIN_TIMEOUT_SECONDS, MAX_TIMEOUT_SECONDS);
        self.write(
            SETTINGS_FILE,
            &format!("timeout_seconds={}\n", self.timeout_seconds),
        );
    }

    /// The names on the blocked list.
    pub fn blocked(&self) -> impl Iterator<Item = &str> {
        self.blocked
            .iter()
            .map(|line| line.trim())
            .filter(|line| !line.is_empty() && !line.starts_with('#'))
    }

    fn names_file(line: &str, path: &Path) -> bool {
        !path.as_os_str().is_empty()
            && (Path::new(line) == path || path.file_name().is_some_and(|name| name == line))
    }

    /// Whether the file at `path` is left unscanned: blocked by the user, or failed too often.
    pub fn skips(&self, path: &Path) -> bool {
        self.blocked().any(|line| Self::names_file(line, path))
            || self
                .failures
                .iter()
                .any(|f| f.path == path && f.quarantined())
    }

    /// Whether the user blocked this plug-in.
    pub fn blocks(&self, info: &PluginInfo) -> bool {
        self.blocked()
            .any(|line| line == info.id || line == info.name || Self::names_file(line, &info.path))
    }

    /// Adds `line` to the blocked list.
    pub fn block(&mut self, line: &str) {
        let line = line.trim().replace(['\n', '\r'], " ");
        if line.is_empty() || self.blocked().any(|l| l == line) {
            return;
        }
        self.blocked.push(line);
        self.save_blocked();
    }

    /// Takes `line` off the blocked list.
    pub fn unblock(&mut self, line: &str) {
        self.blocked.retain(|l| l.trim() != line);
        self.save_blocked();
    }

    /// Takes every line that blocks `info` off the list.
    pub fn allow(&mut self, info: &PluginInfo) {
        self.blocked.retain(|l| {
            let line = l.trim();
            line.starts_with('#')
                || !(line == info.id || line == info.name || Self::names_file(line, &info.path))
        });
        self.save_blocked();
    }

    fn save_blocked(&self) {
        let mut text = self.blocked.join("\n");
        if !text.is_empty() {
            text.push('\n');
        }
        self.write(BLOCKED_FILE, &text);
    }

    /// The scan of `path` failed: counted, for the quarantine.
    pub fn failed(&mut self, path: &Path, reason: Reason) {
        match self.failures.iter_mut().find(|f| f.path == path) {
            Some(f) => {
                f.failures = f.failures.saturating_add(1);
                f.reason = reason;
            }
            None => self.failures.push(Failure {
                path: path.to_path_buf(),
                reason,
                failures: 1,
            }),
        }
        self.save_failures();
    }

    /// `path` listed, or the user asks for it to be tried afresh: its failures are forgotten.
    pub fn forgive(&mut self, path: &Path) {
        let before = self.failures.len();
        self.failures.retain(|f| f.path != path);
        if before != self.failures.len() {
            self.save_failures();
        }
    }

    fn save_failures(&self) {
        match serde_json::to_string_pretty(&self.failures) {
            Ok(text) => self.write(QUARANTINE_FILE, &text),
            Err(error) => tracing::warn!(%error, "quarantine not saved"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use prowave_plugin_host::Format;

    fn info(path: &str) -> PluginInfo {
        PluginInfo {
            format: Format::Clap,
            id: "org.test.synth".into(),
            name: "Synth One".into(),
            vendor: "Test".into(),
            path: PathBuf::from(path),
            instrument: true,
        }
    }

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("prowave-lists-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("temp folder");
        dir
    }

    #[test]
    fn the_time_limit_is_five_seconds_until_set_and_is_kept() {
        let dir = folder("time");
        let mut lists = Lists::load(Some(dir.clone()));
        assert_eq!(lists.timeout(), Duration::from_secs(5));
        lists.set_timeout_seconds(30);
        assert_eq!(Lists::load(Some(dir.clone())).timeout_seconds(), 30);
        lists.set_timeout_seconds(0);
        assert_eq!(lists.timeout_seconds(), 1);
        std::fs::write(dir.join(SETTINGS_FILE), "timeout_seconds=99999\n").expect("write");
        assert_eq!(Lists::load(Some(dir.clone())).timeout_seconds(), 120);
        std::fs::write(dir.join(SETTINGS_FILE), "timeout_seconds=soon\n").expect("write");
        assert_eq!(Lists::load(Some(dir.clone())).timeout_seconds(), 5);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_blocked_list_is_the_users_file_and_keeps_its_comments() {
        let dir = folder("blocked");
        std::fs::write(dir.join(BLOCKED_FILE), "# mine\nBroken.clap\n\n").expect("write");
        let mut lists = Lists::load(Some(dir.clone()));
        assert!(lists.skips(Path::new("/plug-ins/Broken.clap")), "by name");
        assert!(!lists.skips(Path::new("/plug-ins/Fine.clap")));
        lists.block("/plug-ins/Fine.clap");
        assert!(lists.skips(Path::new("/plug-ins/Fine.clap")), "by path");
        let text = std::fs::read_to_string(dir.join(BLOCKED_FILE)).expect("read");
        assert!(text.starts_with("# mine\nBroken.clap\n"), "{text}");
        lists.unblock("Broken.clap");
        assert!(!Lists::load(Some(dir.clone())).skips(Path::new("/plug-ins/Broken.clap")));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_plug_in_is_blocked_by_id_name_or_file_and_allowed_again() {
        let synth = info("/plug-ins/one.clap");
        for line in [
            "org.test.synth",
            "Synth One",
            "one.clap",
            "/plug-ins/one.clap",
        ] {
            let mut lists = Lists::default();
            assert!(!lists.blocks(&synth));
            lists.block(line);
            assert!(lists.blocks(&synth), "{line}");
            lists.allow(&synth);
            assert!(!lists.blocks(&synth), "{line}");
        }
        // An Audio Unit has no file: an empty path matches nothing.
        let mut lists = Lists::default();
        lists.block("x");
        assert!(!lists.blocks(&info("")));
    }

    #[test]
    fn a_file_that_fails_more_than_three_times_is_left_alone() {
        let dir = folder("quarantine");
        let path = Path::new("/plug-ins/crashy.clap");
        let mut lists = Lists::load(Some(dir.clone()));
        for _ in 0..QUARANTINE_AFTER {
            lists.failed(path, Reason::Failed);
        }
        assert!(!lists.skips(path), "three times is forgiven");
        lists.failed(path, Reason::TimedOut);
        assert!(lists.skips(path));
        let mut read = Lists::load(Some(dir.clone()));
        assert!(read.skips(path), "kept in quarantine.json");
        assert_eq!(read.failures[0].reason, Reason::TimedOut);
        read.forgive(path);
        assert!(!Lists::load(Some(dir.clone())).skips(path));
        std::fs::write(dir.join(QUARANTINE_FILE), "not json").expect("write");
        assert!(Lists::load(Some(dir.clone())).failures.is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }
}
