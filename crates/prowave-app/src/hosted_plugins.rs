//! The third-party plug-ins of the session (Logic: Audio Units): the list of what is installed,
//! and the ones the channel strips and instrument slots use.
//!
//! `prowave-plugin-host` does the hosting. This module keeps what the app needs around it:
//!
//! - The **catalog**: every installed CLAP, VST3, LV2 and Audio Unit effect and instrument,
//!   for the pickers and the Plug-in Manager, from the scan ([`scan`]), less what the user
//!   blocked ([`lists`]).
//! - A plug-in runs in a **process of its own** (`prowave --plugin-host`, served by the host
//!   crate): one that crashes while playing leaves its slot passing the sound (an instrument
//!   goes silent) and is started again with the state put aside a few seconds before. One
//!   that keeps crashing is left off, and [`again`] starts it afresh.
//! - The **rack**: the plug-ins in use. An `Insert` or a track holds a number; the rack holds
//!   the loaded plug-in behind it. A plug-in is loaded the first time the engine needs it (the
//!   engine knows the sample rate) and stays loaded while the app runs, so Undo can bring a
//!   removed plug-in back with its settings. [`play`] is how the engine plays one.
pub mod docs;
mod lists;
mod outputs;
mod play;
mod scan;
pub(crate) mod settings;
#[cfg(test)]
mod tests_plugin;

pub use lists::{Failure, Reason, MAX_TIMEOUT_SECONDS, MIN_TIMEOUT_SECONDS};
pub use outputs::{outputs_from_doc, set_outputs};
pub use play::{fx, instrument, private_instances};
pub use prowave_plugin_host::{Format, Instance, PluginInfo};
pub use scan::{run_scan_if_requested, scan, Scan};

use lists::Lists;
use prowave_engine::PLUGIN_BLOCK;
use prowave_plugin_host as host;
use scan::Scanned;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, OnceLock};

/// One plug-in a channel strip uses (or used: see the module comment).
struct Slot {
    info: PluginInfo,
    /// The name the Mixer shows, kept for the life of the app (an `Insert` gives its name as
    /// `&'static str`, like the built-in effects).
    name: &'static str,
    instance: Option<Instance>,
    /// The sample rate `instance` was loaded at.
    rate: f32,
    /// The state from a project file, until the plug-in is loaded (and for good if it is not
    /// installed here, so saving the project keeps it).
    saved: Option<Vec<u8>>,
    /// Why the plug-in could not be loaded.
    error: Option<String>,
    /// The catalog generation (see [`Rack::generation`]) at which a missing plug-in was last
    /// found installed and tried: it is not tried again until the catalog changes.
    checked: Option<u64>,
}

#[derive(Default)]
struct Rack {
    slots: Vec<Slot>,
    /// The installed plug-ins the menus list, sorted (see [`Rack::rebuild`]).
    catalog: Vec<PluginInfo>,
    /// The plug-in files the catalog is built from: the cache's, then each one as it is scanned.
    files: Vec<Scanned>,
    /// The Audio Units of the system's own list, as the last scan found them.
    audio_units: Vec<PluginInfo>,
    /// The time limit, the blocked plug-ins and the files that failed.
    lists: Lists,
    /// Counts the changes to `catalog`: a missing plug-in is looked for again after one.
    generation: u64,
    /// Counts the slots that became loadable again: the engine rebuilds the chains that use
    /// them (see [`revision`]).
    revision: u64,
    scan: Scan,
    /// Asks for a new picture when the catalog changes, since the scan runs on another thread.
    repaint: Option<egui::Context>,
}

impl Rack {
    /// Puts the catalog together again from the Audio Units and the files, and when it changed,
    /// counts the change and asks for a new picture.
    fn rebuild(&mut self) {
        let mut catalog = self.audio_units.clone();
        catalog.extend(self.files.iter().flat_map(|f| f.plugins.iter().cloned()));
        sort(&mut catalog);
        if catalog != self.catalog {
            self.catalog = catalog;
            self.generation += 1;
            self.wake();
        }
    }

    fn wake(&self) {
        if let Some(ctx) = &self.repaint {
            ctx.request_repaint();
        }
    }

    /// Whether `slot` is in use but not installed here. Only once the scan has finished: while it
    /// still looks, a plug-in that is about to be found is not shown as missing.
    fn is_missing(&self, slot: &Slot) -> bool {
        self.scan == Scan::Done
            && slot.error.is_some()
            && installed_in(&self.catalog, &slot.info).is_none()
    }

    /// Finds again the missing plug-ins that are installed now: such a slot takes the installed
    /// entry and is loaded afresh by the engine, with the state the project gave it. A plug-in
    /// that was found but would not load is not tried again until the catalog changes, so that
    /// a broken one is not loaded at every frame.
    fn retry(&mut self) {
        let generation = self.generation;
        let mut resolved = false;
        for slot in &mut self.slots {
            if slot.instance.is_some() || slot.error.is_none() || slot.checked == Some(generation) {
                continue;
            }
            let Some(found) = installed_in(&self.catalog, &slot.info) else {
                continue;
            };
            slot.checked = Some(generation);
            slot.info = found;
            slot.error = None;
            resolved = true;
        }
        if resolved {
            self.revision += 1;
            self.wake();
        }
    }
}

fn rack() -> MutexGuard<'static, Rack> {
    static RACK: OnceLock<Mutex<Rack>> = OnceLock::new();
    RACK.get_or_init(Default::default)
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// The installed plug-in that `info` names: the catalog's entry with the same format and id,
/// else (for a CLAP or VST3 file) the file itself when it is still at its path. An Audio Unit
/// is only found in the catalog: the system finds it, not a path.
fn installed_in(catalog: &[PluginInfo], info: &PluginInfo) -> Option<PluginInfo> {
    catalog
        .iter()
        .find(|c| c.format == info.format && c.id == info.id)
        .cloned()
        .or_else(|| (info.format != Format::AudioUnit && info.path.exists()).then(|| info.clone()))
}

/// Puts `info` in the rack, with the state a project file had for it, and returns its number
/// for an `Insert`. The plug-in is loaded when the engine first plays it.
pub fn add(info: &PluginInfo, saved: Option<Vec<u8>>) -> u32 {
    let mut rack = rack();
    rack.slots.push(Slot {
        info: info.clone(),
        name: Box::leak(info.name.clone().into_boxed_str()),
        instance: None,
        rate: 0.0,
        saved,
        error: None,
        checked: None,
    });
    rack.slots.len() as u32
}

fn with_slot<T>(plugin: u32, f: impl FnOnce(&mut Slot) -> T) -> Option<T> {
    let index = (plugin as usize).checked_sub(1)?;
    rack().slots.get_mut(index).map(f)
}

/// The name of plug-in `plugin` ("Plug-in" for a number the rack does not have).
pub fn name(plugin: u32) -> &'static str {
    with_slot(plugin, |slot| slot.name).unwrap_or("Plug-in")
}

pub fn info(plugin: u32) -> Option<PluginInfo> {
    with_slot(plugin, |slot| slot.info.clone())
}

/// The loaded plug-in, for its window (none until the engine played it, or if it failed).
pub fn instance(plugin: u32) -> Option<Instance> {
    with_slot(plugin, |slot| slot.instance.clone()).flatten()
}

/// Why plug-in `plugin` could not be loaded, if it could not.
pub fn error(plugin: u32) -> Option<String> {
    with_slot(plugin, |slot| slot.error.clone()).flatten()
}

/// The plug-in's state for a project file: from the plug-in when it is loaded, else what the
/// project file it came from had.
pub fn state(plugin: u32) -> Option<Vec<u8>> {
    // A plug-in that crashed has no answer: what was last put aside stands in.
    let (instance, saved) = with_slot(plugin, |slot| (slot.instance.clone(), slot.saved.clone()))?;
    instance.and_then(|i| i.save_state()).or(saved)
}

/// The delay plug-in `plugin` puts on the sound, in samples: its own and the block the engine
/// feeds it in (the block counts before the plug-in is loaded, and when it cannot be).
pub fn latency_samples(plugin: u32) -> usize {
    let own = with_slot(plugin, |slot| {
        slot.instance.as_ref().map_or(0, |i| i.latency_samples())
    })
    .unwrap_or(0);
    PLUGIN_BLOCK + own
}

/// How often a running plug-in's state is put aside, so that one that crashes can be loaded
/// again with nearly the settings it had.
const KEEP_STATE_EVERY: std::time::Duration = std::time::Duration::from_secs(5);
/// How often the missing plug-ins are looked for again (see [`retry_missing`]).
const RETRY_EVERY: std::time::Duration = std::time::Duration::from_secs(1);
/// How often a picture is asked for while a plug-in is loaded: its process can end, or hang,
/// while nothing else draws, and it is [`idle`] that notices.
const WATCH_EVERY: std::time::Duration = std::time::Duration::from_millis(500);

/// Whether `every` has passed since `last` last said yes; a yes starts the wait again.
fn due(last: &Mutex<Option<web_time::Instant>>, every: std::time::Duration) -> bool {
    last.lock().is_ok_and(|mut last| {
        let due = last.is_none_or(|at| at.elapsed() >= every);
        if due {
            *last = Some(web_time::Instant::now());
        }
        due
    })
}

/// Looks again at the plug-ins that were not installed: one that is installed now is loaded by
/// the engine at its next rebuild (see [`revision`]), with the state the project gave it.
pub fn retry_missing() {
    rack().retry();
}

/// Counts the slots that became loadable again. The engine compares it with the last value it
/// built its chains for, and rebuilds the strips that use hosted plug-ins when it changed.
pub fn revision() -> u64 {
    rack().revision
}

/// Whether plug-in `plugin` is in use but not installed here: the scan has finished, it is not
/// in the catalog nor at its file, and it could not be loaded. It keeps its slot and passes the
/// sound through.
pub fn missing(plugin: u32) -> bool {
    let rack = rack();
    (plugin as usize)
        .checked_sub(1)
        .and_then(|index| rack.slots.get(index))
        .is_some_and(|slot| rack.is_missing(slot))
}

/// The frame to ask for a new picture when the catalog changes during the scan. The app gives
/// it once at start.
pub fn set_repaint(ctx: &egui::Context) {
    rack().repaint = Some(ctx.clone());
}

/// Once a frame, on the UI thread: the main-thread work the loaded plug-ins asked for, and now
/// and then a copy of their state.
pub fn idle() {
    static LAST_KEPT: Mutex<Option<web_time::Instant>> = Mutex::new(None);
    static LAST_RETRY: Mutex<Option<web_time::Instant>> = Mutex::new(None);
    if due(&LAST_RETRY, RETRY_EVERY) {
        retry_missing();
    }
    let instances: Vec<(usize, Instance)> = rack()
        .slots
        .iter()
        .enumerate()
        .filter_map(|(i, slot)| Some((i, slot.instance.clone()?)))
        .collect();
    if !instances.is_empty() {
        if let Some(ctx) = &rack().repaint {
            ctx.request_repaint_after(WATCH_EVERY);
        }
    }
    for (index, instance) in &instances {
        instance.idle();
        if instance.crashed() {
            let saved = rack().slots.get(*index).and_then(|slot| slot.saved.clone());
            // Said once a crash: the next call finds it starting or given up.
            if instance.revive(saved) == host::Revival::Starting {
                tracing::debug!("a plug-in that stopped is being started again");
            }
        }
    }
    if due(&LAST_KEPT, KEEP_STATE_EVERY) {
        // Asked without the rack's lock held: the answer comes from another process.
        for (index, instance) in instances {
            if let Some(state) = instance.save_state() {
                if let Some(slot) = rack().slots.get_mut(index) {
                    slot.saved = Some(state);
                }
            }
        }
    }
}

/// Whether plug-in `plugin`'s process ended on its own: it crashed while it was loaded.
pub fn crashed(plugin: u32) -> bool {
    with_slot(plugin, |slot| {
        slot.instance.as_ref().is_some_and(Instance::crashed)
    })
    .unwrap_or(false)
}

/// A new place in the rack for the plug-in of `plugin`, with the state last put aside for it:
/// the number to put in the `Insert` instead, which makes the engine load it afresh. This is
/// how a plug-in that crashed is started again.
pub fn again(plugin: u32) -> Option<u32> {
    let (info, saved) = with_slot(plugin, |slot| (slot.info.clone(), slot.saved.clone()))?;
    Some(add(&info, saved))
}

/// The number of parameters of plug-in `plugin` (none before it is loaded).
pub fn param_count(plugin: u32) -> usize {
    instance(plugin).map_or(0, |i| i.params().len())
}

/// The name of parameter `index` of plug-in `plugin` ("?" when there is none).
pub fn param_name(plugin: u32, index: usize) -> String {
    instance(plugin)
        .and_then(|i| i.params().get(index).map(|p| p.name.clone()))
        .unwrap_or_else(|| "?".to_string())
}

/// The position (0..=1) of parameter `index` of plug-in `plugin`.
pub fn param(plugin: u32, index: usize) -> f32 {
    instance(plugin).map_or(0.0, |i| i.param(index))
}

/// Moves parameter `index` of plug-in `plugin` to position `norm` (0..=1).
pub fn set_param(plugin: u32, index: usize, norm: f32) {
    if let Some(instance) = instance(plugin) {
        instance.set_param(index, norm);
    }
}

/// The plug-ins in use that are loaded, for the Plug-in Manager: name, format, delay in
/// samples.
pub fn loaded() -> Vec<(String, Format, usize)> {
    rack()
        .slots
        .iter()
        .filter_map(|slot| {
            let instance = slot.instance.as_ref()?;
            Some((
                slot.info.name.clone(),
                slot.info.format,
                PLUGIN_BLOCK + instance.latency_samples(),
            ))
        })
        .collect()
}

/// The installed plug-ins found so far, sorted by vendor and name, blocked ones included.
pub fn catalog() -> Vec<PluginInfo> {
    rack().catalog.clone()
}

/// The effects or the instruments of the catalog that may be used.
fn usable(instrument: bool) -> Vec<PluginInfo> {
    let rack = rack();
    rack.catalog
        .iter()
        .filter(|info| info.instrument == instrument && !rack.lists.blocks(info))
        .cloned()
        .collect()
}

/// The installed effects, for the Audio FX menu.
pub fn effects() -> Vec<PluginInfo> {
    usable(false)
}

/// The installed instruments, for the Instrument slot's menu.
pub fn instruments() -> Vec<PluginInfo> {
    usable(true)
}

/// The entry as a menu keeps it: one copy of each, kept for the life of the app, so that a
/// menu line can name it while the scan goes on changing the catalog.
pub fn keep(info: &PluginInfo) -> &'static PluginInfo {
    static KEPT: Mutex<Vec<&'static PluginInfo>> = Mutex::new(Vec::new());
    let mut kept = KEPT.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some(found) = kept.iter().find(|k| **k == info) {
        return found;
    }
    let new: &'static PluginInfo = Box::leak(Box::new(info.clone()));
    kept.push(new);
    new
}

/// Whether the user blocked this plug-in.
pub fn blocked(info: &PluginInfo) -> bool {
    rack().lists.blocks(info)
}

/// Lets a plug-in be used, or blocks it (the Plug-in Manager's Use column). A file that holds
/// only this plug-in is blocked by its path, so that the scan leaves it alone too.
pub fn set_blocked(info: &PluginInfo, block: bool) {
    let mut rack = rack();
    if block {
        let alone = !info.path.as_os_str().is_empty()
            && rack.catalog.iter().filter(|c| c.path == info.path).count() == 1;
        let line = if alone {
            info.path.to_string_lossy().into_owned()
        } else {
            info.id.clone()
        };
        rack.lists.block(&line);
    } else {
        rack.lists.allow(info);
    }
    rack.revision += 1;
    rack.wake();
}

/// The lines of the blocked list, and where the file is.
pub fn blocked_list() -> (Vec<String>, Option<PathBuf>) {
    let rack = rack();
    let lines = rack.lists.blocked().map(str::to_string).collect();
    (lines, rack.lists.blocked_file())
}

/// Adds a line (a file's path or name, a plug-in's ID or name) to the blocked list.
pub fn block(line: &str) {
    let mut rack = rack();
    rack.lists.block(line);
    rack.revision += 1;
    rack.wake();
}

/// Takes a line off the blocked list.
pub fn unblock(line: &str) {
    let mut rack = rack();
    rack.lists.unblock(line);
    rack.revision += 1;
    rack.wake();
}

/// The files that did not list when last scanned.
pub fn failures() -> Vec<Failure> {
    rack().lists.failures.clone()
}

/// Forgets that a file failed (it is out of quarantine) and scans again.
pub fn forgive(path: &std::path::Path) {
    {
        let mut rack = rack();
        rack.lists.forgive(path);
        // Not in the cache any more, so the scan lists it again.
        rack.files.retain(|f| f.path != path);
    }
    scan(true);
}

/// How long one file may take to list its plug-ins, in seconds.
pub fn scan_timeout_seconds() -> u32 {
    rack().lists.timeout_seconds()
}

pub fn set_scan_timeout_seconds(seconds: u32) {
    rack().lists.set_timeout_seconds(seconds);
}

pub fn scan_status() -> Scan {
    rack().scan
}

/// The catalog entry of a plug-in a project file names: the same format and id.
pub fn find(format: Format, id: &str) -> Option<PluginInfo> {
    rack()
        .catalog
        .iter()
        .find(|info| info.format == format && info.id == id)
        .cloned()
}

fn sort(catalog: &mut [PluginInfo]) {
    catalog.sort_by_cached_key(|info| {
        (
            info.vendor.to_lowercase(),
            info.name.to_lowercase(),
            info.format.name(),
        )
    });
}

#[cfg(test)]
mod tests;
