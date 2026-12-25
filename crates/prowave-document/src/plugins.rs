//! LADSPA effects in the app: which plug-ins the computer has (the catalogue, filled by a
//! background scan), which ones the open project uses (a short table, so an insert stays a small
//! copyable value), and starting them for the engine.
//!
//! Logic Pro equivalent: the Plug-in Manager and the plug-in menu of an Audio FX slot. A LADSPA
//! library is native code, so every library is read in a child process with a time limit (a copy
//! of this program started with `--scan-ladspa`); one that crashes or hangs three times is put
//! in `quarantine.json` in the config folder and left alone. Plug-ins that play inside the
//! program (`prowave-ladspa` does the loading and the calls) can still crash it while they run;
//! that is the limit of hosting in one process.

mod effect;
mod scan;

use prowave_engine::{BlockEffect, PLUGIN_BLOCK};
use prowave_ladspa::{Instance, Library, PortKind};
use std::collections::{BTreeMap, HashMap};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::Duration;
use std::time::Instant;

pub use effect::*;
pub use scan::*;

/// The most control inputs shown for a plug-in: the engine's effect parameters.
pub const MAX_CONTROLS: usize = prowave_engine::MAX_FX_PARAMS;
/// The most library files looked at in one folder.
const MAX_FILES_PER_DIR: usize = 4096;
/// A library that fails this many scans is left alone.
pub const MAX_FAILURES: u32 = 3;
/// How long a child process may take to read one library.
pub const SCAN_TIMEOUT: Duration = Duration::from_secs(15);
/// The most output taken from a scanning child.
const MAX_OUTPUT: u64 = 8 * 1024 * 1024;

/// A plug-in the project uses: a number into this module's table. It is `Copy`, so a channel
/// strip's insert stays a plain value; [`lookup`] gives the plug-in back.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PluginId(u32);

/// Which plug-in an insert uses, as the project file keeps it.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct PluginRef {
    /// The library file when the project was saved.
    pub library: PathBuf,
    pub label: String,
    pub unique_id: u64,
    /// For display when the plug-in is missing.
    pub name: String,
}

/// One control input of a plug-in.
#[derive(Clone, Debug, PartialEq)]
pub struct ControlInfo {
    pub name: String,
    /// The LADSPA port number.
    pub port: usize,
    pub min: f32,
    pub max: f32,
    pub default: f32,
    pub toggled: bool,
    pub integer: bool,
    pub log: bool,
}

impl ControlInfo {
    /// The range this control moves through (a broken range becomes 0 to 1; a toggle is 0 to 1).
    pub fn range(&self) -> (f32, f32) {
        if self.toggled {
            return (0.0, 1.0);
        }
        if self.min.is_finite() && self.max.is_finite() && self.min < self.max {
            (self.min, self.max)
        } else {
            (0.0, 1.0)
        }
    }

    /// `value` put into the range (integer and toggled controls are rounded).
    pub fn clamp(&self, value: f32) -> f32 {
        let (lo, hi) = self.range();
        let v = if value.is_finite() { value } else { lo }.clamp(lo, hi);
        if self.integer {
            v.round().clamp(lo.ceil(), hi.floor().max(lo.ceil()))
        } else if self.toggled {
            if v >= 0.5 {
                1.0
            } else {
                0.0
            }
        } else {
            v
        }
    }

    /// The value at position `norm` (0 to 1) along the range.
    pub fn at_norm(&self, norm: f32) -> f32 {
        let (lo, hi) = self.range();
        let t = if norm.is_finite() {
            norm.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let v = if self.log && lo > 0.0 {
            (lo.ln() * (1.0 - t) + hi.ln() * t).exp()
        } else {
            lo + (hi - lo) * t
        };
        self.clamp(v)
    }

    /// The position (0 to 1) of `value` along the range.
    pub fn to_norm(&self, value: f32) -> f32 {
        let (lo, hi) = self.range();
        let v = self.clamp(value);
        let t = if self.log && lo > 0.0 {
            (v.ln() - lo.ln()) / (hi.ln() - lo.ln())
        } else {
            (v - lo) / (hi - lo)
        };
        if t.is_finite() {
            t.clamp(0.0, 1.0)
        } else {
            0.0
        }
    }

    /// The text of `value`: whole numbers for integer controls, "On" / "Off" for toggles.
    pub fn text(&self, value: f32) -> String {
        if self.toggled {
            return if value >= 0.5 { "On" } else { "Off" }.to_string();
        }
        if self.integer {
            return format!("{}", value.round() as i64);
        }
        let a = value.abs();
        if a >= 1000.0 {
            format!("{value:.0}")
        } else if a >= 100.0 {
            format!("{value:.1}")
        } else {
            format!("{value:.2}")
        }
    }
}

/// Everything the app needs to know about one LADSPA plug-in.
#[derive(Clone, Debug, PartialEq)]
pub struct PluginInfo {
    pub library: PathBuf,
    /// The plug-in's number in its library.
    pub index: usize,
    pub unique_id: u64,
    pub label: String,
    pub name: String,
    pub maker: String,
    pub audio_in: usize,
    pub audio_out: usize,
    /// The control inputs, in port order, at most [`MAX_CONTROLS`].
    pub controls: Vec<ControlInfo>,
    /// The control output that reports latency in samples, if the plug-in has one.
    pub latency_port: Option<usize>,
}

impl PluginInfo {
    /// The reference saved in a project.
    pub fn plugin_ref(&self) -> PluginRef {
        PluginRef {
            library: self.library.clone(),
            label: self.label.clone(),
            unique_id: self.unique_id,
            name: self.name.clone(),
        }
    }

    /// Whether this can sit in an Audio FX slot: sound out, and few enough ports to feed.
    pub fn is_effect(&self) -> bool {
        self.audio_out >= 1 && self.audio_out <= MAX_AUDIO_PORTS && self.audio_in <= MAX_AUDIO_PORTS
    }

    /// The default value of every control as a position 0 to 1: what a new insert starts with.
    pub fn default_norms(&self) -> Vec<f32> {
        self.controls.iter().map(|c| c.to_norm(c.default)).collect()
    }
}

impl PluginRef {
    /// Whether `info` is the plug-in this refers to: the same label in a library of the same
    /// file name (a project moves between machines).
    pub fn matches(&self, info: &PluginInfo) -> bool {
        info.label == self.label && info.library.file_name() == self.library.file_name()
    }
}

/// The most audio inputs or outputs a hosted effect may have.
const MAX_AUDIO_PORTS: usize = 4;

/// What a library has, as [`PluginInfo`]s.
fn infos_of(library: &Library, path: &Path) -> Vec<PluginInfo> {
    library
        .plugins()
        .iter()
        .enumerate()
        .map(|(index, p)| {
            let mut controls = Vec::new();
            let mut latency_port = None;
            let (mut audio_in, mut audio_out) = (0, 0);
            for port in &p.ports {
                match port.kind {
                    PortKind::AudioInput => audio_in += 1,
                    PortKind::AudioOutput => audio_out += 1,
                    PortKind::ControlInput if controls.len() < MAX_CONTROLS => {
                        controls.push(ControlInfo {
                            name: port.name.clone(),
                            port: port.index,
                            min: port.min,
                            max: port.max,
                            default: port.default,
                            toggled: port.toggled,
                            integer: port.integer,
                            log: port.logarithmic,
                        });
                    }
                    PortKind::ControlOutput
                        if port.name.to_ascii_lowercase().contains("latency") =>
                    {
                        latency_port = Some(port.index);
                    }
                    _ => {}
                }
            }
            PluginInfo {
                library: path.to_path_buf(),
                index,
                unique_id: p.unique_id,
                label: p.label.clone(),
                name: p.name.clone(),
                maker: p.maker.clone(),
                audio_in,
                audio_out,
                controls,
                latency_port,
            }
        })
        .collect()
}

// ---------------------------------------------------------------------------------------------
// Where plug-ins are.

// ---------------------------------------------------------------------------------------------
// The text a scanning child prints.

// ---------------------------------------------------------------------------------------------
// Quarantine.

// ---------------------------------------------------------------------------------------------
// The registry: the project's plug-ins, the catalogue, and what was learnt about each.

#[derive(Default)]
struct State {
    table: Vec<PluginRef>,
    catalog: Catalog,
    /// The description of each plug-in a project uses, once asked for (`None`: unreadable).
    described: HashMap<u32, Option<PluginInfo>>,
    /// The delay each effect reported when it started, in samples.
    latency: HashMap<u32, usize>,
}

fn state() -> MutexGuard<'static, State> {
    static STATE: OnceLock<Mutex<State>> = OnceLock::new();
    let m = STATE.get_or_init(|| Mutex::new(State::default()));
    // A panic while the lock was held leaves plain data behind: carry on with it.
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// The id for `plugin` (the same one every time for the same plug-in).
pub fn intern(plugin: &PluginRef) -> PluginId {
    let mut s = state();
    if let Some(i) = s
        .table
        .iter()
        .position(|r| r.label == plugin.label && r.library == plugin.library)
    {
        return PluginId(i as u32);
    }
    s.table.push(plugin.clone());
    PluginId((s.table.len() - 1) as u32)
}

/// The plug-in `id` stands for.
pub fn lookup(id: PluginId) -> Option<PluginRef> {
    state().table.get(id.0 as usize).cloned()
}

/// The name to show for `id` (its saved name when the plug-in cannot be found).
pub fn name(id: PluginId) -> String {
    if let Some(info) = info(id) {
        return info.name;
    }
    lookup(id).map_or_else(|| "Plug-in".to_string(), |r| r.name)
}

/// A copy of the catalogue.
pub fn catalog() -> Catalog {
    state().catalog.clone()
}

/// Replaces the catalogue (the scan, and tests).
pub fn set_catalog(catalog: Catalog) {
    let mut s = state();
    s.catalog = catalog;
    s.described.clear();
}

fn quarantine_file() -> PathBuf {
    crate::recent_files::config_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("quarantine.json")
}

/// Starts the background scan of the plug-in folders, once: later calls do nothing until a scan
/// has finished.
pub fn ensure_scanned() {
    {
        let mut s = state();
        if s.catalog.scanned || s.catalog.scanning {
            return;
        }
        s.catalog.scanning = true;
    }
    crate::host::spawn(scan_now);
}

/// Scans again (the Plug-in Manager's Rescan). With `retry_quarantined`, libraries that failed
/// before are tried again.
pub fn rescan(retry_quarantined: bool) {
    {
        let mut s = state();
        if s.catalog.scanning {
            return;
        }
        s.catalog.scanning = true;
    }
    if retry_quarantined {
        let mut q = Quarantine::load(&quarantine_file());
        for lib in q.blocked() {
            q.release(&lib);
        }
        let _ = q.save(&quarantine_file());
    }
    crate::host::spawn(scan_now);
}

fn scan_now() {
    let exe = std::env::current_exe().ok();
    let file = quarantine_file();
    let mut quarantine = Quarantine::load(&file);
    let found = scan_all(
        &search_paths(),
        exe.as_deref(),
        SCAN_TIMEOUT,
        &mut quarantine,
    );
    if let Err(e) = quarantine.save(&file) {
        tracing::warn!("cannot save {}: {e}", file.display());
    }
    set_catalog(found);
}

/// What is known about plug-in `id`: from the catalogue, else read from its library (in a child
/// process) the first time it is asked for.
pub fn info(id: PluginId) -> Option<PluginInfo> {
    let reference = lookup(id)?;
    {
        let s = state();
        if let Some(i) = s.catalog.plugins.iter().find(|i| reference.matches(i)) {
            return Some(i.clone());
        }
        if let Some(known) = s.described.get(&id.0) {
            return known.clone();
        }
    }
    // Not in the catalogue (a project from another machine, a library outside the search
    // folders): read it once, in a child process.
    let described = resolve_library(&reference).and_then(|path| {
        let exe = std::env::current_exe().ok()?;
        scan_library_isolated(&exe, &path, SCAN_TIMEOUT)
            .ok()?
            .into_iter()
            .find(|i| i.label == reference.label)
    });
    state().described.insert(id.0, described.clone());
    described
}

/// The settings a new effect starts with: each control's default, as a position 0 to 1.
pub fn default_params(id: PluginId) -> [f32; prowave_engine::MAX_FX_PARAMS] {
    let mut params = prowave_engine::FxKind::Plugin.defaults();
    if let Some(info) = info(id) {
        for (slot, norm) in params.iter_mut().zip(info.default_norms()) {
            *slot = norm;
        }
    }
    params
}

/// The delay the effect reported when it started, in samples (0 before it started).
pub fn reported_latency(id: PluginId) -> usize {
    state().latency.get(&id.0).copied().unwrap_or(0)
}

/// The plug-in reference saved in a project file.
pub fn to_doc(id: PluginId) -> Option<prowave_project::PluginDoc> {
    let r = lookup(id)?;
    Some(prowave_project::PluginDoc {
        format: "LADSPA".to_string(),
        library: r.library.to_string_lossy().into_owned(),
        label: r.label,
        unique_id: r.unique_id,
        name: r.name,
        ..Default::default()
    })
}

/// The plug-in a project file names (nothing for a format or label that makes no sense).
pub fn from_doc(doc: &prowave_project::PluginDoc) -> Option<PluginId> {
    if !doc.format.eq_ignore_ascii_case("ladspa")
        || doc.label.trim().is_empty()
        || doc.library.trim().is_empty()
    {
        return None;
    }
    Some(intern(&PluginRef {
        library: PathBuf::from(&doc.library),
        label: doc.label.clone(),
        unique_id: doc.unique_id,
        name: doc.name.chars().take(128).collect(),
    }))
}

// ---------------------------------------------------------------------------------------------
// Running a plug-in as an Audio FX effect.

#[cfg(test)]
mod tests;
