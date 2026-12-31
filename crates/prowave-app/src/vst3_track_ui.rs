//! Explicit, experimental VST3 instrument selection. Project metadata is never authorization
//! to execute native code. Scan and activation validation happen in a bounded child process.
use crate::{
    i18n::tr,
    model::{Project, TrackKind, Vst3InstrumentUse},
    vst3_instrument_cli::{ConfigRequest, ConfigResponse, Parameter},
};
use serde::{Deserialize, Serialize};
use std::{
    io::{Read, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        mpsc::{self, Receiver},
        Mutex, OnceLock,
    },
    time::{Duration, Instant},
};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
struct Approval {
    #[serde(default = "prowave_project::default_vst3_format")]
    format: String,
    path: String,
    class_id: String,
    stamp: String,
}

fn approvals_path() -> Option<PathBuf> {
    crate::recent_files::config_dir().map(|p| p.join("vst3i-approved.json"))
}

fn approvals() -> &'static Mutex<Vec<Approval>> {
    static CACHE: OnceLock<Mutex<Vec<Approval>>> = OnceLock::new();
    CACHE.get_or_init(|| {
        let saved = approvals_path()
            .and_then(|p| std::fs::read(p).ok())
            .filter(|data| data.len() < 1_000_000)
            .and_then(|data| serde_json::from_slice(&data).ok())
            .unwrap_or_default();
        Mutex::new(saved)
    })
}

/// Canonicalize an explicit plug-in path and hash the actual package content (including
/// relative entry names and types). A same-length replacement with a restored timestamp is
/// not trusted. Internal bundle symlinks are hashed by path and resolved in-bundle target,
/// never traversed recursively. External links, special files and unbounded packages fail closed.
fn fingerprint(path: &Path) -> Option<(String, String)> {
    use sha2::{Digest, Sha256};
    const MAX_ENTRIES: usize = 8192;
    const MAX_BYTES: u64 = 512 * 1024 * 1024;
    let canonical = std::fs::canonicalize(path).ok()?;
    let canonical_text = canonical.to_str()?.to_owned();
    let mut stack = vec![canonical.clone()];
    let mut items = 0usize;
    let mut remaining = MAX_BYTES;
    let mut hash = Sha256::new();
    hash.update(b"ProWave VST3i approval content v2");
    let mut buffer = [0u8; 64 * 1024];
    while let Some(p) = stack.pop() {
        items += 1;
        if items > MAX_ENTRIES {
            return None;
        }
        let m = std::fs::symlink_metadata(&p).ok()?;
        // Reject escaping package entries even if an intermediate directory was replaced.
        let resolved = std::fs::canonicalize(&p).ok()?;
        if !resolved.starts_with(&canonical) {
            return None;
        }
        let relative = p.strip_prefix(&canonical).ok()?.to_str()?.as_bytes();
        hash.update((relative.len() as u64).to_le_bytes());
        hash.update(relative);
        if m.file_type().is_symlink() {
            // Legitimate macOS framework version links frequently occur inside VST3 bundles.
            // Their canonical target must be an in-bundle ordinary file or directory; all
            // physical target content is already hashed by the non-following traversal.
            let link = std::fs::read_link(&p).ok()?;
            let link_bytes = link.to_str()?.as_bytes();
            let target = resolved.strip_prefix(&canonical).ok()?.to_str()?.as_bytes();
            let target_meta = std::fs::symlink_metadata(&resolved).ok()?;
            if !target_meta.is_dir() && !target_meta.is_file() {
                return None;
            }
            hash.update([2]);
            hash.update((link_bytes.len() as u64).to_le_bytes());
            hash.update(link_bytes);
            hash.update((target.len() as u64).to_le_bytes());
            hash.update(target);
        } else if m.is_dir() {
            hash.update([0]);
            let mut children = std::fs::read_dir(&p)
                .ok()?
                .take(MAX_ENTRIES + 1)
                .map(|entry| entry.map(|e| e.path()))
                .collect::<Result<Vec<_>, _>>()
                .ok()?;
            if items
                .saturating_add(stack.len())
                .saturating_add(children.len())
                > MAX_ENTRIES
            {
                return None;
            }
            children.sort();
            stack.extend(children);
        } else if m.is_file() {
            hash.update([1]);
            hash.update(m.len().to_le_bytes());
            if m.len() > remaining {
                return None;
            }
            let mut file = std::fs::File::open(&p).ok()?;
            let opened = file.metadata().ok()?;
            if !opened.is_file()
                || opened.len() != m.len()
                || opened.modified().ok() != m.modified().ok()
            {
                return None;
            }
            let mut left = m.len();
            while left > 0 {
                let n = left.min(buffer.len() as u64) as usize;
                file.read_exact(&mut buffer[..n]).ok()?;
                hash.update(&buffer[..n]);
                left -= n as u64;
            }
            // Detect modifications during the scan; neither growth nor truncation is approved.
            if file.read(&mut buffer[..1]).ok()? != 0 {
                return None;
            }
            let final_meta = std::fs::symlink_metadata(&p).ok()?;
            if !final_meta.is_file()
                || final_meta.len() != m.len()
                || final_meta.modified().ok() != m.modified().ok()
            {
                return None;
            }
            remaining -= m.len();
        } else {
            return None;
        }
    }
    let stamp = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
    Some((canonical_text, stamp))
}

#[cfg(test)]
fn valid_class(id: &str) -> bool {
    prowave_project::Vst3InstrumentDoc::valid_class_id("vst3", id)
}

fn same_class(format: &str, a: &str, b: &str) -> bool {
    if format == "vst3" {
        a.eq_ignore_ascii_case(b)
    } else {
        a == b
    }
}

fn recorded_approval(instrument: &Vst3InstrumentUse) -> Option<Approval> {
    approvals()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .find(|a| {
            a.path == instrument.path
                && a.format == instrument.format
                && same_class(&a.format, &a.class_id, &instrument.class_id)
        })
        .cloned()
}

fn key(instrument: &Vst3InstrumentUse) -> Option<Approval> {
    if !prowave_project::Vst3InstrumentDoc::valid_class_id(&instrument.format, &instrument.class_id)
        || crate::vst3_instrument_cli::path_format(Path::new(&instrument.path)) != instrument.format
    {
        return None;
    }
    let (path, stamp) = fingerprint(Path::new(&instrument.path))?;
    Some(Approval {
        format: instrument.format.clone(),
        path,
        stamp,
        class_id: if instrument.format == "vst3" {
            instrument.class_id.to_ascii_lowercase()
        } else {
            instrument.class_id.clone()
        },
    })
}

/// Native runtime graduation is platform-specific. A cross-compile alone does not certify
/// a native host; Windows/macOS remain preview until their native CI and device checks pass.
pub fn instrument_title_for(format: &str) -> &'static str {
    if format == "clap" {
        tr("CLAP Instrument")
    } else {
        instrument_title()
    }
}

pub fn instrument_title() -> &'static str {
    if cfg!(all(target_os = "linux", target_arch = "x86_64"))
        || matches!(option_env!("PROWAVE_NATIVE_VST3I_VERIFIED"), Some("1"))
    {
        tr("VST3 Instrument")
    } else {
        tr("VST3 Instrument (Beta)")
    }
}

/// Call only when the requested instrument changes (or after reapproval), not on the audio thread.
pub fn is_approved(instrument: &Vst3InstrumentUse) -> bool {
    // Do not touch arbitrary persisted paths before checking a local opt-in. In particular
    // an untrusted project must not cause network share access through canonicalization.
    let known = recorded_approval(instrument);
    known.is_some_and(|known| key(instrument).is_some_and(|actual| actual == known))
}

/// Test-only consent for the original synthetic VST3 fixture; no user configuration is
/// written and the temporary approval is visible to the offline worker until the guard drops.
#[cfg(test)]
pub(crate) fn approve_bounce_fixture_for_test(instrument: &Vst3InstrumentUse) -> impl Drop {
    struct Guard(Option<Approval>);
    impl Drop for Guard {
        fn drop(&mut self) {
            if let Some(key) = self.0.take() {
                approvals()
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .retain(|a| a != &key);
            }
        }
    }
    let key = key(instrument).expect("synthetic VST3 fixture content fingerprint");
    let mut list = approvals().lock().unwrap_or_else(|e| e.into_inner());
    if list.contains(&key) {
        Guard(None)
    } else {
        list.push(key.clone());
        Guard(Some(key))
    }
}

static APPROVAL_REVISION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Changes only after explicit user validation and consent were durably recorded.
pub fn approval_revision() -> u64 {
    APPROVAL_REVISION.load(std::sync::atomic::Ordering::Relaxed)
}

fn approve(k: Approval) -> Result<(), String> {
    let path = approvals_path().ok_or_else(|| "No local configuration directory".to_string())?;
    let mut entries = approvals().lock().unwrap_or_else(|e| e.into_inner());
    let mut next = entries.clone();
    next.retain(|a| !(a.path == k.path && a.format == k.format && a.class_id == k.class_id));
    next.push(k);
    if next.len() > 1024 {
        next.remove(0);
    }
    std::fs::create_dir_all(path.parent().ok_or("Invalid approval path")?)
        .map_err(|e| e.to_string())?;
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, serde_json::to_vec(&next).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    std::fs::rename(tmp, path).map_err(|e| e.to_string())?;
    *entries = next;
    APPROVAL_REVISION.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    Ok(())
}

#[derive(Clone, Debug, Deserialize)]
struct Found {
    #[serde(default = "prowave_project::default_vst3_format")]
    format: String,
    class_id: String,
    name: String,
    #[serde(default)]
    vendor: String,
    path: String,
}

fn child(args: &[&std::ffi::OsStr]) -> Result<Vec<u8>, String> {
    child_with_input(args, None)
}
fn child_with_input(args: &[&std::ffi::OsStr], input: Option<Vec<u8>>) -> Result<Vec<u8>, String> {
    let mut child = Command::new(std::env::current_exe().map_err(|e| e.to_string())?)
        .args(args)
        .stdin(if input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| e.to_string())?;
    if let Some(input) = input {
        let mut stdin = child.stdin.take().ok_or("No configuration pipe")?;
        std::thread::spawn(move || {
            let _ = stdin.write_all(&input);
        });
    }
    let pipe = child.stdout.take().ok_or("No scan output")?;
    let (reader_tx, reader_rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut bytes = Vec::new();
        let result = pipe.take(1_048_577).read_to_end(&mut bytes).map(|_| bytes);
        let _ = reader_tx.send(result);
    });
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                if !status.success() {
                    return Err("VST3 instrument scan or activation failed".into());
                }
                let bytes = reader_rx
                    .recv_timeout(Duration::from_secs(2))
                    .map_err(|_| "Scan output timed out")?
                    .map_err(|e| e.to_string())?;
                if bytes.len() > 1_048_576 {
                    return Err("Scan output too large".into());
                }
                return Ok(bytes);
            }
            Ok(None) if started.elapsed() < Duration::from_secs(12) => {
                std::thread::sleep(Duration::from_millis(20))
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("VST3 instrument scan or activation timed out".into());
            }
        }
    }
}

fn scan(path: PathBuf) -> Result<Vec<Found>, String> {
    let format = crate::vst3_instrument_cli::path_format(&path);
    let host_format = if format == "clap" {
        prowave_plugin_host::Format::Clap
    } else {
        prowave_plugin_host::Format::Vst3
    };
    if crate::hosted_plugins::library_blocked(host_format, &path) {
        return Err("Instrument library is blocked".into());
    }
    let bytes = child(&["--scan-vst3-instruments".as_ref(), path.as_os_str()])?;
    let requested = std::fs::canonicalize(&path).map_err(|e| e.to_string())?;
    let mut found: Vec<Found> = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    // The scan's response cannot select a different binary than the one the user chose.
    found.retain(|f| {
        f.format == format
            && prowave_project::Vst3InstrumentDoc::valid_class_id(format, &f.class_id)
            && !f.name.is_empty()
            && f.name.len() < 512
            && std::fs::canonicalize(&f.path).is_ok_and(|p| p == requested)
    });
    found.truncate(128);
    if found.is_empty() {
        Err("No supported instruments found".into())
    } else {
        Ok(found)
    }
}

type Validated = (Vst3InstrumentUse, Approval, Vec<Parameter>);
fn validate(mut i: Vst3InstrumentUse, changes: Vec<(u32, f32)>) -> Result<Validated, String> {
    if crate::hosted_plugins::library_blocked(i.host_format(), Path::new(&i.path)) {
        return Err("VST3 instrument library is blocked".into());
    }
    let before = key(&i).ok_or("Unable to fingerprint VST3 instrument")?;
    let mut merged: Vec<(u32, f32)> = i
        .parameters
        .iter()
        .copied()
        .map(|(index, value)| (index, value.min(1_000_000) as f32 / 1_000_000.))
        .collect();
    for (index, value) in changes {
        if let Some(p) = merged.iter_mut().find(|p| p.0 == index) {
            p.1 = value;
        } else {
            merged.push((index, value));
        }
    }
    let input = serde_json::to_vec(&ConfigRequest {
        state_hex: i.state_hex.clone(),
        changes: merged,
    })
    .map_err(|e| e.to_string())?;
    let response = child_with_input(
        &[
            "--configure-vst3-instrument".as_ref(),
            Path::new(&i.path).as_os_str(),
            i.class_id.as_ref(),
        ],
        Some(input),
    )?;
    let after = key(&i).ok_or("Unable to fingerprint VST3 instrument")?;
    if before != after {
        return Err("VST3 instrument changed during validation".into());
    }
    let result: ConfigResponse = serde_json::from_slice(&response).map_err(|e| e.to_string())?;
    if !prowave_project::Vst3InstrumentDoc::valid_state_hex(&result.state_hex) {
        return Err("Invalid VST3 state returned".into());
    }
    if !result.state_hex.is_empty() {
        i.state_hex = result.state_hex;
        // Child has already applied these override values to its captured component state.
        i.parameters.clear();
    }
    i.parameter_info = result
        .parameters
        .iter()
        .take(128)
        .map(|p| {
            (
                p.name.chars().take(128).collect(),
                (p.value.clamp(0., 1.) * 1_000_000.).round() as u32,
            )
        })
        .collect();
    i.path = after.path.clone();
    Ok((i, after, result.parameters))
}

#[derive(Clone)]
struct Target {
    track: usize,
    rev: u64,
    name: String,
    previous: Option<Vst3InstrumentUse>,
}
impl Target {
    fn new(ti: usize, p: &Project) -> Option<Self> {
        let t = p
            .tracks
            .get(ti)
            .filter(|t| t.kind == TrackKind::Instrument)?;
        Some(Self {
            track: ti,
            rev: p.song_rev,
            name: t.name.clone(),
            previous: t.vst3_instrument.clone(),
        })
    }
    /// Keep a live editor bound to its original channel. Other editors/MIDI may change
    /// normalized overrides without replacing the instrument; refresh those values rather
    /// than silently turning a visible editor into a no-op.
    fn refresh_live(&mut self, p: &Project) -> bool {
        let Some(old) = self.previous.as_ref() else {
            return false;
        };
        let Some(track) = p
            .tracks
            .get(self.track)
            .filter(|t| t.kind == TrackKind::Instrument && t.name == self.name)
        else {
            return false;
        };
        let Some(current) = track.vst3_instrument.as_ref() else {
            return false;
        };
        if current.path != old.path
            || current.class_id != old.class_id
            || current.format != old.format
            || current.state_hex != old.state_hex
        {
            return false;
        }
        if p.song_rev != self.rev && p.selected_track != self.track {
            return false;
        }
        if current != old {
            self.previous = Some(current.clone());
        }
        self.rev = p.song_rev;
        true
    }

    fn matches(&self, p: &Project) -> bool {
        p.song_rev == self.rev
            && p.tracks.get(self.track).is_some_and(|t| {
                t.kind == TrackKind::Instrument
                    && t.name == self.name
                    && t.vst3_instrument == self.previous
            })
    }
}

/// Apply only after successful validation and explicit approval. Previous sound is untouched
/// while the scan or child validation is running, or if the user cancels or it fails.
fn install(p: &mut Project, target: &Target, instrument: Vst3InstrumentUse) -> bool {
    if !target.matches(p) {
        return false;
    }
    let t = &mut p.tracks[target.track];
    if t.vst3_instrument.as_ref().is_none_or(|old| {
        old.path != instrument.path
            || old.class_id != instrument.class_id
            || old.format != instrument.format
    }) {
        t.auto.instrument.clear();
        t.auto.cancel_macro();
    }
    t.vst3_instrument = Some(instrument);
    // Keep the existing built-in source as fallback for an unavailable external instrument.
    p.song_rev = p.song_rev.wrapping_add(1);
    true
}

#[derive(Default)]
pub struct State {
    request_path: Option<bool>,
    requested_format: String,
    target: Option<Target>,
    scanning: Option<Receiver<Result<Vec<Found>, String>>>,
    validating: Option<Receiver<Result<Validated, String>>>,
    ready: Option<Validated>,
    initial_parameters: Vec<f32>,
    applying: bool,
    reactivating: bool,
    search: String,
    opening_overrides: Vec<(u32, u32)>,
    compare_saved: Option<Vec<(u32, u32)>>,
    found: Vec<Found>,
    message: Option<String>,
    open: bool,
}

impl State {
    pub fn request(&mut self, ti: usize, p: &Project, directory: bool) {
        self.request_hosted(ti, p, directory, "vst3");
    }
    #[cfg(any(test, all(target_os = "linux", target_pointer_width = "64")))]
    pub fn request_clap(&mut self, ti: usize, p: &Project) {
        self.request_hosted(ti, p, false, "clap");
    }
    pub fn path_format(&self) -> &str {
        if self.requested_format == "clap" {
            "clap"
        } else {
            "vst3"
        }
    }
    fn request_hosted(&mut self, ti: usize, p: &Project, directory: bool, format: &str) {
        if self.open {
            return;
        }
        let Some(target) = Target::new(ti, p) else {
            return;
        };
        *self = Self {
            target: Some(target),
            request_path: Some(directory),
            requested_format: format.into(),
            open: true,
            ..Self::default()
        };
    }
    pub fn take_path_request(&mut self) -> Option<bool> {
        self.request_path.take()
    }
    pub fn complete_path(&mut self, path: Option<PathBuf>) {
        if self.target.is_none() {
            return;
        }
        let Some(path) = path else {
            *self = Self::default();
            return;
        };
        if crate::vst3_instrument_cli::path_format(&path) != self.path_format() {
            self.message =
                Some("The selected file does not match the requested instrument format".into());
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.scanning = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send(scan(path));
        });
    }
    fn start_validate(&mut self, i: Vst3InstrumentUse) {
        self.start_configure(i, Vec::new());
    }
    fn start_configure(&mut self, i: Vst3InstrumentUse, changes: Vec<(u32, f32)>) {
        let (tx, rx) = mpsc::channel();
        self.validating = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send(validate(i, changes));
        });
    }
    pub fn approve_existing(&mut self, ti: usize, p: &Project) {
        if self.open {
            return;
        }
        let Some(target) = Target::new(ti, p) else {
            return;
        };
        let Some(i) = target.previous.clone() else {
            return;
        };
        *self = Self {
            target: Some(target),
            open: true,
            reactivating: true,
            ..Self::default()
        };
        self.start_validate(i);
    }
    /// Open an existing instrument's real persisted parameter metadata without launching a
    /// second plug-in. This edits track values; the isolated engine applies them when active.
    pub fn edit_existing(&mut self, ti: usize, p: &Project) {
        if self.open {
            return;
        }
        let Some(target) = Target::new(ti, p) else {
            return;
        };
        let Some(i) = target.previous.clone() else {
            return;
        };
        let Some(key) = recorded_approval(&i) else {
            *self = Self {
                target: Some(target),
                open: true,
                message: Some(tr("Instrument needs reactivation.").into()),
                ..Self::default()
            };
            return;
        };
        let parameters: Vec<_> = i
            .parameter_info
            .iter()
            .take(128)
            .enumerate()
            .map(|(index, (name, initial))| {
                let value = i
                    .parameters
                    .iter()
                    .find(|(n, _)| *n == index as u32)
                    .map_or(*initial, |(_, v)| *v);
                Parameter {
                    index: index as u32,
                    name: name.clone(),
                    value: value.min(1_000_000) as f32 / 1_000_000.,
                }
            })
            .collect();
        let initial_parameters = parameters.iter().map(|p| p.value).collect();
        *self = Self {
            target: Some(target),
            open: true,
            initial_parameters,
            opening_overrides: i.parameters.clone(),
            ..Self::default()
        };
        if parameters.is_empty() {
            self.start_validate(i);
        } else {
            self.ready = Some((i, key, parameters));
        }
    }
    pub fn show(&mut self, ctx: &egui::Context, p: &mut Project) {
        if !self.open {
            return;
        }
        if let Some(rx) = &self.scanning {
            match rx.try_recv() {
                Ok(Ok(found)) => {
                    self.found = found;
                    self.scanning = None;
                }
                Ok(Err(e)) => {
                    self.message = Some(e);
                    self.scanning = None;
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.message = Some("VST3 instrument scan failed".into());
                    self.scanning = None;
                }
                Err(mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint_after(Duration::from_millis(50))
                }
            }
        }
        if let Some(rx) = &self.validating {
            match rx.try_recv() {
                Ok(Ok((i, k, parameters))) => {
                    self.validating = None;
                    if !self.applying && !self.reactivating && !parameters.is_empty() {
                        self.initial_parameters = parameters.iter().map(|p| p.value).collect();
                        if let Some(target) = self.target.as_mut().filter(|t| t.matches(p)) {
                            if let Some(old) = p.tracks[target.track]
                                .vst3_instrument
                                .as_mut()
                                .filter(|old| {
                                    old.path == i.path
                                        && old.class_id == i.class_id
                                        && old.format == i.format
                                        && recorded_approval(old).as_ref() == Some(&k)
                                })
                            {
                                old.parameter_info = i.parameter_info.clone();
                                self.opening_overrides = old.parameters.clone();
                                target.previous = Some(old.clone());
                            }
                        }

                        self.ready = Some((i, k, parameters));
                    } else if let Some(t) = &self.target {
                        if t.matches(p) {
                            match approve(k) {
                                Ok(()) => {
                                    install(p, t, i);
                                    *self = Self::default();
                                    return;
                                }
                                Err(e) => self.message = Some(e),
                            }
                        } else {
                            self.message =
                                Some("Track changed; choose the instrument again".into());
                        }
                    }
                }
                Ok(Err(e)) => {
                    self.message = Some(e);
                    self.validating = None;
                    self.applying = false;
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.message = Some("VST3 instrument activation failed".into());
                    self.validating = None;
                }
                Err(mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint_after(Duration::from_millis(50))
                }
            }
        }
        let mut open = self.open;
        let mut selected = None;
        let mut apply = false;
        let mut live_changes = Vec::new();
        let mut retry = false;
        let mut compare = false;
        let mut revert = false;
        // A ready result already contains a fingerprint from explicit child validation.
        // Consult the recorded approval without rescanning a bundle on every slider frame.
        let mut live = self
            .ready
            .as_ref()
            .zip(self.target.as_ref().and_then(|t| t.previous.as_ref()))
            .is_some_and(|((i, key, _), previous)| {
                i.path == previous.path
                    && i.class_id == previous.class_id
                    && i.format == previous.format
                    && approvals()
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .contains(key)
            });
        if live && !self.target.as_mut().is_some_and(|t| t.refresh_live(p)) {
            live = false;
            self.ready = None;
            // Do not leave a temporary comparison active if an unrelated edit invalidates
            // the editor. Restore only if this exact instrument still occupies that channel.
            if let Some(saved) = self.compare_saved.take() {
                if let Some(t) = self.target.as_ref() {
                    if let Some(track) = p
                        .tracks
                        .get_mut(t.track)
                        .filter(|track| track.name == t.name && track.vst3_instrument == t.previous)
                    {
                        if let Some(i) = track.vst3_instrument.as_mut() {
                            i.parameters = saved;
                            p.song_rev = p.song_rev.wrapping_add(1);
                        }
                    }
                }
            }
            self.message = Some(tr("Editor target changed; reopen instrument editor.").into());
        }
        let shown_format = self
            .ready
            .as_ref()
            .map(|(i, _, _)| i.format.as_str())
            .or_else(|| {
                self.target
                    .as_ref()
                    .and_then(|t| t.previous.as_ref())
                    .map(|i| i.format.as_str())
            })
            .unwrap_or(self.path_format());
        let shown_clap = shown_format == "clap";
        egui::Window::new(instrument_title_for(shown_format))
            .id(egui::Id::unique("vst3_track_beta"))
            .open(&mut open)
            .default_width(520.)
            .resizable(true)
            .show(ctx, |ui| {
                ui.label(tr("Only load plug-ins you trust."));
                if shown_clap {
                    ui.small(tr(
                        "Multiple mono or stereo CLAP outputs are mixed into this track. Separate output routing is not supported.",
                    ));
                }
                if let Some(i) = self.target.as_ref().and_then(|t| t.previous.as_ref()) {
                    ui.heading(&i.name);
                    ui.collapsing(tr("Instrument details"), |ui| {
                        ui.label(&i.path);
                        ui.monospace(&i.class_id);
                    });
                }
                if self.scanning.is_some() {
                    ui.spinner();
                    ui.label(tr("Scanning…"));
                } else if self.validating.is_some() {
                    ui.spinner();
                    ui.label(tr("Loading…"));
                } else if let Some((_, _, parameters)) = self.ready.as_mut() {
                    ui.label(if live {
                        tr("Track instrument parameters")
                    } else {
                        tr("Configure instrument parameters before activation")
                    });
                    if live {
                        ui.small(tr(
                            "Values are saved with the track; reactivate if sound is unavailable.",
                        ));
                    }
                    ui.horizontal(|ui| {
                        ui.label(tr("Search parameters"));
                        ui.add(egui::TextEdit::singleline(&mut self.search).desired_width(180.));
                    });
                    let query = self.search.to_lowercase();
                    let compare_allowed = live
                        && self
                            .target
                            .as_ref()
                            .and_then(|t| p.tracks.get(t.track))
                            .is_some_and(|t| {
                                !p.recording
                                    && matches!(
                                        t.auto.mode,
                                        crate::model::AutoMode::Off | crate::model::AutoMode::Read
                                    )
                                    && parameters.iter().all(|par| {
                                        crate::automation::editable(
                                            t,
                                            prowave_engine::AutoTarget::Instrument {
                                                param: par.index as u8,
                                            },
                                        )
                                    })
                            });
                    if live {
                        ui.horizontal(|ui| {
                            let comparison = ui.add_enabled(
                                compare_allowed,
                                egui::Button::new(if self.compare_saved.is_some() {
                                    tr("Restore edited values")
                                } else {
                                    tr("Compare opening values")
                                }),
                            );
                            #[cfg(test)]
                            ui.ctx().data_mut(|d| {
                                d.insert_temp(egui::Id::unique("vst3i_compare"), comparison.rect)
                            });
                            if comparison.clicked() {
                                compare = true;
                            }
                            if ui
                                .add_enabled(
                                    compare_allowed,
                                    egui::Button::new(tr("Revert to opening values")),
                                )
                                .clicked()
                            {
                                revert = true;
                            }
                        });
                    }
                    egui::ScrollArea::vertical()
                        .max_height(350.)
                        .show(ui, |ui| {
                            for parameter in parameters {
                                if !query.is_empty()
                                    && !parameter.name.to_lowercase().contains(&query)
                                {
                                    continue;
                                }
                                let target = prowave_engine::AutoTarget::Instrument {
                                    param: parameter.index as u8,
                                };
                                let track = if live {
                                    self.target.as_ref().and_then(|t| p.tracks.get(t.track))
                                } else {
                                    None
                                };
                                let editable = self.compare_saved.is_none()
                                    && track.is_none_or(|t| crate::automation::editable(t, target));
                                if let Some(t) = track {
                                    parameter.value =
                                        crate::automation::shown_value(t, target, p.position_beats);
                                }
                                let response = ui.add_enabled(
                                    editable,
                                    egui::Slider::new(&mut parameter.value, 0.0..=1.0)
                                        .text(&parameter.name),
                                );
                                #[cfg(test)]
                                ui.ctx().data_mut(|d| {
                                    d.insert_temp(
                                        egui::Id::unique(("vst3i_slider", parameter.index)),
                                        response.rect,
                                    )
                                });
                                if live && (response.changed() || response.drag_stopped()) {
                                    live_changes.push((
                                        parameter.index,
                                        parameter.value,
                                        response.drag_stopped() || !response.dragged(),
                                    ));
                                }
                            }
                        });
                    if ui
                        .button(if live {
                            tr("Done")
                        } else {
                            tr("Apply and activate")
                        })
                        .clicked()
                    {
                        apply = true;
                    }
                } else {
                    for f in &self.found {
                        if ui.button(format!("{} · {}", f.name, f.vendor)).clicked() {
                            selected = Some(Vst3InstrumentUse {
                                format: f.format.clone(),
                                path: f.path.clone(),
                                class_id: f.class_id.clone(),
                                name: f.name.clone(),
                                state_hex: String::new(),
                                parameters: Vec::new(),
                                parameter_info: Vec::new(),
                            });
                        }
                    }
                }
                if let Some(e) = &self.message {
                    ui.colored_label(egui::Color32::LIGHT_RED, e);
                    if self.validating.is_none()
                        && self.scanning.is_none()
                        && self
                            .target
                            .as_ref()
                            .is_some_and(|t| t.previous.is_some() && t.matches(p))
                        && ui.button(tr("Retry reactivation")).clicked()
                    {
                        retry = true;
                    }
                }
            });
        if live && (compare || revert || !open || apply) {
            if let Some(target) = self.target.as_mut().filter(|t| t.matches(p)) {
                if let Some(inst) = p.tracks[target.track].vst3_instrument.as_mut() {
                    // A/B is a temporary parameter override snapshot, not an automation gesture.
                    // Preserve absent overrides exactly and never generate/write automation lanes.
                    let next = if revert {
                        self.compare_saved = None;
                        Some(self.opening_overrides.clone())
                    } else if compare {
                        if let Some(saved) = self.compare_saved.take() {
                            Some(saved)
                        } else {
                            self.compare_saved = Some(inst.parameters.clone());
                            Some(self.opening_overrides.clone())
                        }
                    } else {
                        self.compare_saved.take()
                    };
                    if let Some(next) = next {
                        inst.parameters = next;
                        target.previous = Some(inst.clone());
                        p.song_rev = p.song_rev.wrapping_add(1);
                        target.rev = p.song_rev;
                    }
                }
            }
        }
        if live && !live_changes.is_empty() {
            if let Some(target) = self.target.as_mut().filter(|t| t.matches(p)) {
                if let Some(inst) = p.tracks[target.track].vst3_instrument.as_mut() {
                    let _ = inst;
                    let beat = p.position_beats;
                    let playing = p.playing;
                    let track = &mut p.tracks[target.track];
                    for (index, value, released) in live_changes {
                        let target = prowave_engine::AutoTarget::Instrument { param: index as u8 };
                        if crate::automation::editable(track, target) {
                            if track.auto.mode == crate::model::AutoMode::Write {
                                track.auto.shown = target;
                            }
                            crate::automation::moved(track, target, value);
                            if released {
                                crate::automation::released(track, target, beat, playing);
                            }
                        }
                    }
                    target.previous = track.vst3_instrument.clone();
                    p.song_rev = p.song_rev.wrapping_add(1);
                    target.rev = p.song_rev;
                }
            }
        }
        if !open || (apply && live) {
            *self = Self::default();
        } else if apply {
            if let Some((i, _, params)) = self.ready.as_ref() {
                let i = i.clone();
                let changes = params
                    .iter()
                    .zip(&self.initial_parameters)
                    .filter(|(p, old)| p.value.to_bits() != old.to_bits())
                    .map(|(p, _)| (p.index, p.value))
                    .collect();
                self.applying = true;
                self.start_configure(i, changes);
            }
        } else if retry {
            if let Some(i) = self.target.as_ref().and_then(|t| t.previous.clone()) {
                self.ready = None;
                self.message = None;
                self.reactivating = true;
                self.start_validate(i);
            }
        } else if let Some(i) = selected {
            self.start_validate(i);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn test_instrument() -> Vst3InstrumentUse {
        Vst3InstrumentUse {
            format: "vst3".into(),
            path: "/missing/target.vst3".into(),
            class_id: "00112233445566778899aabbccddeeff".into(),
            name: "Test".into(),
            state_hex: String::new(),
            parameters: Vec::new(),
            parameter_info: vec![("Gain".into(), 500_000)],
        }
    }
    #[test]
    fn no_implicit_approval_from_project_metadata() {
        assert!(!is_approved(&test_instrument()));
        assert!(!valid_class("arbitrary class"));
    }
    #[test]
    fn clap_approval_is_format_and_case_specific_and_picker_requests_clap() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("original.clap");
        std::fs::write(&path, b"synthetic test material, not executed").unwrap();
        let mut i = test_instrument();
        i.format = "clap".into();
        i.class_id = "org.prowave.TestSynth".into();
        i.path = path.to_string_lossy().into_owned();
        let before = key(&i).unwrap();
        i.path = before.path.clone();
        let _approval = approve_bounce_fixture_for_test(&i);
        assert!(is_approved(&i));
        i.class_id = "org.prowave.testsynth".into();
        assert!(!is_approved(&i));
        i.class_id = "org.prowave.TestSynth".into();
        i.format = "vst3".into();
        assert!(!is_approved(&i));
        let mut state = State::default();
        state.request_clap(0, &Project::empty());
        assert_eq!(state.path_format(), "clap");
        assert_eq!(state.take_path_request(), Some(false));
        state.complete_path(None);
        assert!(!state.open);
    }

    #[test]
    fn selection_stays_with_same_track_and_keeps_fallback() {
        let mut p = Project::empty();
        p.tracks[0].epiano = Some(crate::model::EPianoUse::default());
        let target = Target::new(0, &p).unwrap();
        assert!(install(&mut p, &target, test_instrument()));
        assert!(p.tracks[0].epiano.is_some());
        assert!(p.tracks[0].vst3_instrument.is_some());
        assert!(!install(&mut p, &target, test_instrument()));
    }
    #[cfg(unix)]
    #[test]
    fn in_bundle_framework_symlink_is_hashed_but_external_target_is_refused() {
        let temp = tempfile::tempdir().unwrap();
        let package = temp.path().join("Synthetic.vst3");
        std::fs::create_dir_all(package.join("Versions/A")).unwrap();
        std::fs::write(package.join("Versions/A/lib"), b"original").unwrap();
        std::os::unix::fs::symlink("A", package.join("Versions/Current")).unwrap();
        let a = fingerprint(&package).unwrap();
        std::fs::write(package.join("Versions/A/lib"), b"modified").unwrap();
        assert_ne!(fingerprint(&package).unwrap(), a);
        let external = temp.path().join("outside");
        std::fs::write(&external, b"external").unwrap();
        std::os::unix::fs::symlink(&external, package.join("escape")).unwrap();
        assert!(fingerprint(&package).is_none());
    }
    #[test]
    fn package_fingerprint_changes_when_binary_replaced_and_metadata_is_not_consent() {
        let temp = tempfile::tempdir().unwrap();
        let package = temp.path().join("Synthetic.vst3");
        std::fs::create_dir(&package).unwrap();
        let binary = package.join("instrument");
        std::fs::write(&binary, b"test binary metadata").unwrap();
        let mut i = test_instrument();
        i.path = package.to_str().unwrap().to_string();
        let before = key(&i).unwrap();
        i.path = before.path.clone();
        assert!(!is_approved(&i));
        let _approval = approve_bounce_fixture_for_test(&i);
        assert!(is_approved(&i));
        let modified = std::fs::metadata(&binary).unwrap().modified().unwrap();
        std::fs::write(&binary, b"new! binary metadata").unwrap();
        let file = std::fs::OpenOptions::new()
            .write(true)
            .open(&binary)
            .unwrap();
        file.set_times(std::fs::FileTimes::new().set_modified(modified))
            .unwrap();
        assert_eq!(std::fs::metadata(&binary).unwrap().len(), 20);
        assert_eq!(
            std::fs::metadata(&binary).unwrap().modified().unwrap(),
            modified
        );
        assert_ne!(key(&i).unwrap(), before);
        assert!(!is_approved(&i));
    }

    #[test]
    fn actual_live_parameter_slider_writes_track_override_without_reselecting() {
        let mut p = Project::empty();
        let mut instrument = test_instrument();
        instrument.path = "/nonexistent/prowave-synthetic-slider-ui.vst3".into();
        let key = Approval {
            format: instrument.format.clone(),
            path: instrument.path.clone(),
            class_id: instrument.class_id.clone(),
            stamp: "synthetic-ui-fixture".into(),
        };
        // Only a test-local in-memory approval; no actual file or binary is opened.
        approvals().lock().unwrap().push(key.clone());
        p.tracks[0].vst3_instrument = Some(instrument.clone());
        let mut state = State {
            target: Target::new(0, &p),
            ready: Some((
                instrument.clone(),
                key.clone(),
                vec![Parameter {
                    index: 0,
                    name: "Gain".into(),
                    value: 0.5,
                }],
            )),
            open: true,
            ..State::default()
        };
        let revision = p.song_rev;
        let mut h = crate::ui_test::Harness::new(900.0, 700.0);
        h.settle(|ui| state.show(ui.ctx(), &mut p));
        let rect = h
            .ctx
            .data(|d| d.get_temp::<egui::Rect>(egui::Id::unique(("vst3i_slider", 0u32))))
            .expect("slider painted");
        h.drag(
            &[
                rect.left_center() + egui::vec2(40., 0.),
                rect.left_center() + egui::vec2(80., 0.),
            ],
            egui::PointerButton::Primary,
            |ui| state.show(ui.ctx(), &mut p),
        );
        approvals().lock().unwrap().retain(|a| a != &key);
        let after = p.tracks[0].vst3_instrument.as_ref().unwrap();
        assert_eq!(after.path, instrument.path);
        assert_eq!(after.state_hex, instrument.state_hex);
        assert_eq!(
            after.parameters.len(),
            1,
            "slider wrote an actual persistent override"
        );
        assert_eq!(after.parameters[0].0, 0);
        assert_ne!(after.parameters[0].1, 500_000);
        assert!(p.song_rev > revision);
        assert!(
            state.validating.is_none(),
            "live slider does not relaunch the configuration child"
        );
    }

    #[test]
    fn cached_editor_refreshes_external_changes_and_compares_real_overrides_without_child() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("cached.vst3");
        std::fs::write(&file, b"synthetic editor metadata fixture").unwrap();
        let mut i = test_instrument();
        i.path = std::fs::canonicalize(file)
            .unwrap()
            .to_string_lossy()
            .into();
        i.parameters = vec![(0, 400_000)];
        let _approval = approve_bounce_fixture_for_test(&i);
        let mut p = Project::empty();
        p.tracks[0].vst3_instrument = Some(i);
        let mut s = State::default();
        s.edit_existing(0, &p);
        assert!(s.ready.is_some() && s.validating.is_none());
        let mut h = crate::ui_test::Harness::new(900., 720.);
        p.tracks[0].vst3_instrument.as_mut().unwrap().parameters = vec![(0, 850_000)];
        p.song_rev = p.song_rev.wrapping_add(1);
        h.settle(|ui| s.show(ui.ctx(), &mut p));
        let button = h
            .ctx
            .data(|d| d.get_temp::<egui::Rect>(egui::Id::unique("vst3i_compare")))
            .expect("compare button");
        h.click(button.center(), |ui| s.show(ui.ctx(), &mut p));
        assert_eq!(
            p.tracks[0].vst3_instrument.as_ref().unwrap().parameters,
            vec![(0, 400_000)]
        );
        assert!(s.compare_saved.is_some());
        h.settle(|ui| s.show(ui.ctx(), &mut p));
        let button = h
            .ctx
            .data(|d| d.get_temp::<egui::Rect>(egui::Id::unique("vst3i_compare")))
            .unwrap();
        h.click(button.center(), |ui| s.show(ui.ctx(), &mut p));
        assert_eq!(
            p.tracks[0].vst3_instrument.as_ref().unwrap().parameters,
            vec![(0, 850_000)]
        );
        assert!(s.compare_saved.is_none());
        assert!(p.tracks[0].auto.instrument.is_empty());
        p.tracks[0].vst3_instrument.as_mut().unwrap().class_id =
            "ffffffffffffffffffffffffffffffff".into();
        h.settle(|ui| s.show(ui.ctx(), &mut p));
        assert!(s.ready.is_none() && s.message.is_some());
    }

    #[test]
    fn cancel_keeps_previous_source() {
        let mut p = Project::empty();
        p.tracks[0].epiano = Some(crate::model::EPianoUse::default());
        let mut s = State::default();
        s.request(0, &p, false);
        assert_eq!(s.take_path_request(), Some(false));
        s.complete_path(None);
        assert!(p.tracks[0].epiano.is_some());
        assert!(p.tracks[0].vst3_instrument.is_none());
    }
}
