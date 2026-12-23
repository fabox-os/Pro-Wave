//! The scan of the installed plug-ins. Listing a CLAP or VST3 file runs its code, so each
//! file is listed in a child process (`prowave --scan-plugin`), for no longer than the user's
//! time limit: a plug-in that crashes or hangs there costs one file, not the session. The
//! result is kept in the configuration folder and a file is scanned again only when it
//! changes. Every start reads that cache at once, so the menus list the last run's plug-ins
//! before the scan has looked at anything; the scan then adds the new files, redoes the
//! changed ones and drops the removed ones. What [`super::lists`] names is left alone.
use super::lists::Lists;
#[cfg(not(any(test, feature = "test-support")))]
use super::lists::Reason;
use super::rack;
use prowave_plugin_host::{self as host, Format, PluginInfo};
#[cfg(not(any(test, feature = "test-support")))]
use std::path::Path;
use std::path::PathBuf;

/// How far the scan of the installed plug-ins is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Scan {
    #[default]
    NotStarted,
    /// Files done, files in all.
    Running(usize, usize),
    Done,
}

/// One scanned file as the cache keeps it.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Scanned {
    pub format: Format,
    pub path: PathBuf,
    pub stamp: u64,
    pub plugins: Vec<PluginInfo>,
}

/// A plug-in file on disk now, with the stamp that tells whether it changed.
#[derive(Clone, Debug, PartialEq)]
struct Found {
    format: Format,
    path: PathBuf,
    stamp: u64,
}

/// What a scan does with the cache and the files on disk: the files to list anew (the new ones,
/// and those whose stamp changed, or all of them for a rescan) and the cached files that are gone.
#[derive(Debug, Default, PartialEq)]
struct Plan {
    scan: Vec<Found>,
    forget: Vec<(Format, PathBuf)>,
}

fn plan(known: &[Scanned], on_disk: &[Found], rescan_all: bool, lists: &Lists) -> Plan {
    let scan = on_disk
        .iter()
        .filter(|f| !lists.skips(&f.path))
        .filter(|f| {
            rescan_all
                || !known
                    .iter()
                    .any(|k| k.format == f.format && k.path == f.path && k.stamp == f.stamp)
        })
        .cloned()
        .collect();
    let forget = known
        .iter()
        .filter(|k| {
            !on_disk
                .iter()
                .any(|f| f.format == k.format && f.path == k.path)
        })
        .map(|k| (k.format, k.path.clone()))
        .collect();
    Plan { scan, forget }
}

fn cache_text(files: &[Scanned]) -> String {
    let mut out = String::new();
    for file in files {
        out.push_str(&format!(
            "file\t{}\t{}\t{}\n",
            file.format.name(),
            file.stamp,
            file.path.to_string_lossy().replace(['\t', '\n', '\r'], " ")
        ));
        for info in &file.plugins {
            out.push_str(&host::info_line(info));
            out.push('\n');
        }
    }
    out
}

fn parse_cache(text: &str) -> Vec<Scanned> {
    let mut files: Vec<Scanned> = Vec::new();
    for line in text.lines() {
        let mut parts = line.split('\t');
        if parts.next() == Some("file") {
            let format = parts.next().and_then(Format::from_name);
            let stamp = parts.next().and_then(|s| s.parse().ok());
            if let (Some(format), Some(stamp), Some(path)) = (format, stamp, parts.next()) {
                files.push(Scanned {
                    format,
                    path: PathBuf::from(path),
                    stamp,
                    plugins: Vec::new(),
                });
            }
        } else if let Some(file) = files.last_mut() {
            if let Some(info) = host::parse_info_line(line, file.format, &file.path) {
                file.plugins.push(info);
            }
        }
    }
    files
}

/// When `path` was last changed, in seconds (0 when unknown), to tell a new version of a
/// plug-in from the one in the cache. A bundle is a folder: its program is what changes.
#[cfg(not(any(test, feature = "test-support")))]
fn stamp(path: &Path) -> u64 {
    let of = |p: &Path| {
        std::fs::metadata(p)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_secs())
    };
    let inner = path.join("Contents");
    of(path).max(if inner.is_dir() { of(&inner) } else { 0 })
}

#[cfg(not(any(test, feature = "test-support")))]
fn cache_file() -> Option<PathBuf> {
    Some(crate::recent_files::config_dir()?.join("plugins.txt"))
}

/// The cache of the last scan, as far as it reads. Tests never touch the configuration folder.
#[cfg(not(any(test, feature = "test-support")))]
fn read_cache() -> Vec<Scanned> {
    cache_file()
        .and_then(|file| std::fs::read_to_string(file).ok())
        .map(|text| parse_cache(&text))
        .unwrap_or_default()
}

#[cfg(any(test, feature = "test-support"))]
fn read_cache() -> Vec<Scanned> {
    Vec::new()
}

fn load_lists() -> Lists {
    // Tests keep the lists in memory: what the rack has stays.
    #[cfg(any(test, feature = "test-support"))]
    {
        rack().lists.clone()
    }
    #[cfg(not(any(test, feature = "test-support")))]
    {
        Lists::load(crate::recent_files::config_dir())
    }
}

/// The CLAP, VST3 and LV2 files on disk now, with their stamps. Audio Units are not files.
#[cfg(not(any(test, feature = "test-support")))]
fn on_disk_files() -> Vec<Found> {
    [Format::Clap, Format::Vst3, Format::Lv2]
        .into_iter()
        .flat_map(|format| {
            host::installed(format).into_iter().map(move |path| Found {
                format,
                stamp: stamp(&path),
                path,
            })
        })
        .collect()
}

/// Lists one file's plug-ins in a child process; a file that does not list gives none and is
/// counted against it.
#[cfg(not(any(test, feature = "test-support")))]
fn list(format: Format, path: &Path) -> Vec<PluginInfo> {
    let timeout = rack().lists.timeout();
    let outcome = match std::env::current_exe() {
        Ok(program) => host::scan_in_child(&program, format, path, timeout),
        Err(_) => host::ScanOutcome::Failed,
    };
    let reason = match outcome {
        host::ScanOutcome::Listed(found) => {
            rack().lists.forgive(path);
            return found;
        }
        host::ScanOutcome::TimedOut => Reason::TimedOut,
        host::ScanOutcome::Failed => Reason::Failed,
    };
    tracing::warn!(file = %path.display(), ?reason, "plug-in scan failed");
    rack().lists.failed(path, reason);
    Vec::new()
}

/// The scanning child process: when the arguments are `--scan-plugin <format> <path>`, lists
/// that file's plug-ins on standard output and returns true (the caller then exits).
pub fn run_scan_if_requested(args: &[std::ffi::OsString]) -> bool {
    host::serve_scan_if_requested(args)
}

/// Starts the scan of the installed plug-ins on a background thread, unless one runs or (without
/// `again`) one has finished. Without `again` the cache of the last run is read here first, so
/// the menus list its plug-ins at once. With `again`, every file is scanned anew (the Plug-in
/// Manager's Rescan), and the catalog stays as it is until each file is done.
pub fn scan(again: bool) {
    {
        let mut rack = rack();
        match rack.scan {
            Scan::Running(..) => return,
            Scan::Done if !again => return,
            _ => rack.scan = Scan::Running(0, 0),
        }
    }
    // The user's files are read again: they may have been edited.
    let lists = load_lists();
    rack().lists = lists;
    if !again {
        // The cache is small, so reading it here is quick. A file that is gone is left out now.
        let cached: Vec<Scanned> = read_cache()
            .into_iter()
            .filter(|f| f.path.exists())
            .collect();
        let mut rack = rack();
        rack.files = cached;
        rack.rebuild();
    }
    // Tests have no app program to run as the scanning child; they see an empty catalog.
    #[cfg(any(test, feature = "test-support"))]
    {
        rack().scan = Scan::Done;
    }
    #[cfg(not(any(test, feature = "test-support")))]
    crate::host::spawn(move || run_scan(again));
}

/// The scan on its thread: the plug-in files on disk that are new or changed since the cache was
/// written are listed in child processes, and the catalog follows as each one is done. The
/// cache is written at the end, without the files that are gone.
#[cfg(not(any(test, feature = "test-support")))]
fn run_scan(again: bool) {
    let found = on_disk_files();
    let plan = {
        let rack = rack();
        plan(&rack.files, &found, again, &rack.lists)
    };
    // Audio Units come from the system's own list: no plug-in code runs.
    let audio_units = host::scan_audio_units();
    {
        let mut rack = rack();
        rack.audio_units = audio_units;
        rack.files
            .retain(|f| !plan.forget.contains(&(f.format, f.path.clone())));
        rack.rebuild();
    }
    let total = plan.scan.len();
    for (done, file) in plan.scan.into_iter().enumerate() {
        // Listed outside the rack's lock: a child process can take a while.
        let plugins = list(file.format, &file.path);
        let entry = Scanned {
            format: file.format,
            path: file.path,
            stamp: file.stamp,
            plugins,
        };
        let mut rack = rack();
        match rack
            .files
            .iter()
            .position(|f| f.format == entry.format && f.path == entry.path)
        {
            Some(at) => rack.files[at] = entry,
            None => rack.files.push(entry),
        }
        rack.rebuild();
        rack.scan = Scan::Running(done + 1, total);
    }
    let files = rack().files.clone();
    if let Some(file) = cache_file() {
        if let Some(dir) = file.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(file, cache_text(&files));
    }
    let mut rack = rack();
    rack.scan = Scan::Done;
    // A plug-in that was missing may be installed now, and the menus show the final list.
    rack.retry();
    rack.wake();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info(name: &str) -> PluginInfo {
        PluginInfo {
            format: Format::Clap,
            id: format!("org.test.{name}"),
            name: name.to_string(),
            vendor: "Test\tVendor".to_string(),
            path: PathBuf::from("/plug-ins/test.clap"),
            instrument: name == "Two",
        }
    }

    #[test]
    fn the_cache_reads_back_what_it_wrote() {
        let files = vec![
            Scanned {
                format: Format::Clap,
                path: PathBuf::from("/plug-ins/test.clap"),
                stamp: 42,
                plugins: vec![info("One"), info("Two")],
            },
            Scanned {
                format: Format::Vst3,
                path: PathBuf::from("/plug-ins/broken.vst3"),
                stamp: 7,
                plugins: Vec::new(),
            },
        ];
        let read = parse_cache(&cache_text(&files));
        assert_eq!(read.len(), 2);
        assert_eq!(read[0].plugins.len(), 2);
        assert_eq!(read[0].plugins[1].name, "Two");
        assert!(read[0].plugins[1].instrument && !read[0].plugins[0].instrument);
        assert_eq!(
            read[0].plugins[0].vendor, "Test Vendor",
            "a tab becomes a space"
        );
        assert_eq!(read[0].plugins[0].path, files[0].path);
        assert_eq!((read[1].format, read[1].stamp), (Format::Vst3, 7));
        assert!(read[1].plugins.is_empty(), "a file that failed stays known");
    }

    #[test]
    fn a_damaged_cache_is_read_as_far_as_it_makes_sense() {
        let read = parse_cache("plugin\tlost\tLost\n\nfile\tNo Format\t1\t/x\nfile\tCLAP\tx\t/y\n");
        assert!(read.is_empty());
    }

    fn found(format: Format, path: &str, stamp: u64) -> Found {
        Found {
            format,
            path: PathBuf::from(path),
            stamp,
        }
    }

    fn cached(format: Format, path: &str, stamp: u64, plugins: Vec<PluginInfo>) -> Scanned {
        Scanned {
            format,
            path: PathBuf::from(path),
            stamp,
            plugins,
        }
    }

    #[test]
    fn a_launch_lists_new_and_changed_files_and_forgets_removed_ones() {
        let known = vec![
            cached(Format::Clap, "/plug-ins/same.clap", 1, vec![info("Same")]),
            cached(Format::Clap, "/plug-ins/changed.clap", 2, vec![info("Old")]),
            cached(Format::Vst3, "/plug-ins/gone.vst3", 3, vec![info("Gone")]),
        ];
        let on_disk = vec![
            found(Format::Clap, "/plug-ins/same.clap", 1),
            found(Format::Clap, "/plug-ins/changed.clap", 5),
            found(Format::Clap, "/plug-ins/new.clap", 4),
        ];
        let plan = plan(&known, &on_disk, false, &Lists::default());
        assert_eq!(
            plan.scan,
            vec![
                found(Format::Clap, "/plug-ins/changed.clap", 5),
                found(Format::Clap, "/plug-ins/new.clap", 4),
            ],
            "the unchanged file is read from the cache"
        );
        assert_eq!(
            plan.forget,
            vec![(Format::Vst3, PathBuf::from("/plug-ins/gone.vst3"))]
        );
    }

    #[test]
    fn a_rescan_lists_every_file_again_but_not_the_blocked_ones() {
        let known = vec![
            cached(Format::Clap, "/plug-ins/a.clap", 1, vec![info("A")]),
            cached(Format::Clap, "/plug-ins/b.clap", 2, vec![info("B")]),
        ];
        let on_disk = vec![
            found(Format::Clap, "/plug-ins/a.clap", 1),
            found(Format::Clap, "/plug-ins/blocked.clap", 1),
        ];
        let mut lists = Lists::default();
        lists.block("blocked.clap");
        let plan = plan(&known, &on_disk, true, &lists);
        assert_eq!(plan.scan, on_disk[..1]);
        assert_eq!(
            plan.forget,
            vec![(Format::Clap, PathBuf::from("/plug-ins/b.clap"))]
        );
    }

    #[test]
    fn an_empty_cache_and_an_empty_folder_plan_nothing() {
        assert_eq!(plan(&[], &[], false, &Lists::default()), Plan::default());
    }
}
