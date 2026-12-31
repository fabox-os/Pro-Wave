//! The third-party plug-ins of the session (Logic: Audio Units): the list of what is installed,
//! and the ones a channel strip uses.
//!
//! `prowave-plugin-host` does the hosting. This module keeps what the app needs around it:
//!
//! - The **catalog**: every installed CLAP, VST3 and Audio Unit effect, for the Audio FX picker
//!   and the Plug-in Manager. Listing a CLAP or VST3 file runs its code, so each file is scanned
//!   in a child process (`prowave --scan-plugin`): a plug-in that crashes or hangs there costs
//!   one file, not the session. The result is kept in the configuration folder and a file is
//!   scanned again only when it changes. Every start reads that cache at once, so the menus
//!   list the last run's plug-ins before the scan has looked at anything, then the scan adds
//!   the new files, redoes the changed ones and drops the removed ones.
//! - A plug-in runs in a **process of its own** (`prowave --plugin-host`, served by the host
//!   crate): one that crashes while playing leaves its slot passing the sound, and [`again`]
//!   starts it afresh with the state put aside a few seconds before.
//! - The **rack**: the plug-ins in use. An `Insert` holds a number; the rack holds the loaded
//!   plug-in behind it. A plug-in is loaded the first time the engine needs it (the engine
//!   knows the sample rate) and stays loaded while the app runs, so Undo can bring a removed
//!   plug-in back with its settings.
use prowave_engine::{BlockEffect, Fx, PLUGIN_BLOCK};
use prowave_plugin_host as host;
pub use prowave_plugin_host::{Format, Instance, PluginInfo};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, OnceLock};

#[path = "plugin_blocks.rs"]
mod blocks;
pub(crate) use blocks::{Entry as BlockEntry, Key as BlockKey};

/// The command-line flag of the scanning child process: `--scan-plugin <format> <path>`.
pub const SCAN_ARG: &str = "--scan-plugin";
/// The longest one file may take to list its plug-ins.
#[cfg(not(test))]
const SCAN_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(30);

/// One plug-in a channel strip uses (or used: see the module comment).
struct Slot {
    info: PluginInfo,
    // Canonical key computed off the audio thread, not once per control or UI frame.
    block_key: Option<BlockKey>,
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

impl Slot {
    fn blocked(&self, blocks: &blocks::Store) -> bool {
        self.block_key
            .as_ref()
            .is_some_and(|key| blocks.blocked(key))
    }
}

/// How far the scan of the installed plug-ins is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Scan {
    #[default]
    NotStarted,
    /// Files done, files in all.
    Running(usize, usize),
    Done,
}

#[derive(Default)]
struct Rack {
    slots: Vec<Slot>,
    blocks: blocks::Store,
    /// The installed plug-ins the menus list, sorted (see [`Rack::rebuild`]).
    catalog: Vec<PluginInfo>,
    /// The plug-in files the catalog is built from: the cache's, then each one as it is scanned.
    files: Vec<Scanned>,
    /// The Audio Units of the system's own list, as the last scan found them.
    audio_units: Vec<PluginInfo>,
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
    /// Called only on the application's UI thread: close disabled editors and retire the
    /// instance, retaining its most recent state for undo and explicit re-enabling.
    fn retire_blocked(&mut self) {
        for slot in &mut self.slots {
            if slot.blocked(&self.blocks) {
                retire(slot);
            }
        }
    }

    /// Native libraries that have no discovered audio-effect class (instrument-only or scan
    /// failures). Show these as library rows in the manager, never as insert picker items.
    fn unlisted_libraries(&self) -> Vec<BlockKey> {
        let mut keys = Vec::new();
        for key in self
            .files
            .iter()
            .filter(|file| file.plugins.is_empty())
            .filter_map(|file| BlockKey::library(file.format, &file.path))
            .chain(
                self.blocks
                    .problem_entries()
                    .iter()
                    .map(|entry| entry.key.clone()),
            )
        {
            if !keys.contains(&key)
                && !self
                    .catalog
                    .iter()
                    .any(|info| BlockKey::of(info).as_ref() == Some(&key))
            {
                keys.push(key);
            }
        }
        keys
    }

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
        !slot.blocked(&self.blocks)
            && self.scan == Scan::Done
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
            if slot.blocked(&self.blocks)
                || slot.instance.is_some()
                || slot.error.is_none()
                || slot.checked == Some(generation)
            {
                continue;
            }
            let Some(found) =
                installed_in(&self.catalog, &slot.info).filter(|i| !self.blocks.blocked_info(i))
            else {
                continue;
            };
            slot.checked = Some(generation);
            slot.block_key = BlockKey::of(&found);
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

fn retire(slot: &mut Slot) {
    if let Some(instance) = slot.instance.take() {
        instance.close_editor();
        if let Some(saved) = instance.save_state() {
            slot.saved = Some(saved);
        }
    }
}

fn rack() -> MutexGuard<'static, Rack> {
    static RACK: OnceLock<Mutex<Rack>> = OnceLock::new();
    RACK.get_or_init(|| {
        let file = if cfg!(test) {
            None
        } else {
            crate::recent_files::config_dir().map(|dir| dir.join("plugin-blocks.json"))
        };
        Mutex::new(Rack {
            blocks: blocks::Store::load(file),
            ..Default::default()
        })
    })
    .lock()
    .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// The same eligibility check is used by the independent VST3 instrument loader.
pub(crate) fn library_blocked(format: Format, path: &Path) -> bool {
    BlockKey::library(format, path).is_some_and(|key| rack().blocks.blocked(&key))
}

pub(crate) fn blocked(plugin: u32) -> bool {
    let rack = rack();
    (plugin as usize)
        .checked_sub(1)
        .and_then(|i| rack.slots.get(i))
        .is_some_and(|slot| slot.blocked(&rack.blocks))
}

pub(crate) fn key_blocked(key: &BlockKey) -> bool {
    rack().blocks.blocked(key)
}

pub(crate) fn blocked_entries() -> Vec<BlockEntry> {
    rack().blocks.blocked_entries()
}

pub(crate) fn set_blocked(key: BlockKey, name: String, disable: bool) -> std::io::Result<()> {
    let mut rack = rack();
    if rack.blocks.set(key.clone(), name, disable)? {
        rack.generation += 1;
        rack.revision += 1;
        // Force a fresh load (or dry path) on the next engine sync, not a stale error from a
        // previous quarantine. No project insert or saved plug-in state is removed.
        for slot in &mut rack.slots {
            if slot.block_key.as_ref() == Some(&key) {
                slot.checked = None;
                slot.error = None;
            }
        }
        if disable {
            rack.retire_blocked();
        }
        rack.wake();
    }
    Ok(())
}

/// The installed plug-in that `info` names: the catalog's entry with the same format and id,
/// else (for a CLAP or VST3 file) the file itself when it is still at its path. An Audio Unit
/// is only found in the catalog: the system finds it, not a path.
fn installed_in(catalog: &[PluginInfo], info: &PluginInfo) -> Option<PluginInfo> {
    catalog
        .iter()
        .find(|c| c.format == info.format && c.id == info.id)
        .cloned()
        .or_else(|| {
            let there = match info.format {
                // Built into the program.
                Format::Bundled => true,
                Format::AudioUnit => false,
                Format::Clap | Format::Vst3 | Format::Lv2 => info.path.exists(),
            };
            there.then(|| info.clone())
        })
}

/// Private snapshots of hosted effects for offline rendering. A hosted processor contains mutable
/// audio-thread state: cloning the live rack's processor into a second engine is not safe.
/// Each insert receives a distinct local ID and a fresh instance, even when two live inserts
/// refer to the same rack slot. Only immutable metadata, opaque state and parameters cross
/// from the project/UI thread into the export worker.
#[derive(Clone)]
struct OfflineSpec {
    info: Option<PluginInfo>,
    saved: Option<Vec<u8>>,
    values: Vec<f32>,
    disabled: bool,
    /// A known missing/crashed live effect is already dry in the mix; a working effect that
    /// cannot be recreated for an export is instead an explicit export error.
    required: bool,
}

pub(crate) struct OfflinePlugins {
    specs: Vec<std::sync::Arc<OfflineSpec>>,
}

struct OfflineSlot {
    spec: std::sync::Arc<OfflineSpec>,
    instance: Option<Instance>,
    attempted: bool,
    failure: Option<String>,
}

thread_local! {
    static OFFLINE_RACK: std::cell::RefCell<Option<Vec<OfflineSlot>>> = const { std::cell::RefCell::new(None) };
}

impl OfflinePlugins {
    pub(crate) fn capture(project: &mut crate::model::Project) -> Self {
        let mut specs = Vec::new();
        let mut by_live_id = std::collections::HashMap::<u32, std::sync::Arc<OfflineSpec>>::new();
        for insert in project
            .tracks
            .iter_mut()
            .flat_map(|t| t.inserts.iter_mut())
            .chain(project.master_inserts.iter_mut())
        {
            if insert.hosted == 0 {
                continue;
            }
            let id = insert.hosted;
            let spec = by_live_id.entry(id).or_insert_with(|| {
                let values = instance(id).map_or_else(Vec::new, |instance| {
                    (0..instance.params().len())
                        .map(|i| instance.param(i))
                        .collect()
                });
                std::sync::Arc::new(OfflineSpec {
                    info: info(id),
                    saved: state(id),
                    values,
                    disabled: blocked(id),
                    required: error(id).is_none() && !crashed(id),
                })
            });
            specs.push(spec.clone());
            insert.hosted = specs.len() as u32;
        }
        Self { specs }
    }

    /// Reset to freshly loaded, independent DSP for every stem. The scope lasts until the
    /// offline engine has been dropped, so no UI or live audio thread can reach its instances.
    pub(crate) fn with<R>(&self, work: impl FnOnce() -> R) -> R {
        struct Restore(Option<Vec<OfflineSlot>>);
        impl Drop for Restore {
            fn drop(&mut self) {
                OFFLINE_RACK.with(|rack| {
                    rack.replace(self.0.take());
                });
            }
        }
        let slots = self
            .specs
            .iter()
            .map(|spec| OfflineSlot {
                spec: spec.clone(),
                instance: None,
                attempted: false,
                failure: None,
            })
            .collect();
        let _restore = Restore(OFFLINE_RACK.with(|rack| rack.replace(Some(slots))));
        work()
    }
}

fn offline_processor(plugin: u32, sample_rate: f32) -> Option<Option<host::Processor>> {
    OFFLINE_RACK.with(|rack| {
        let mut rack = rack.borrow_mut();
        let slots = rack.as_mut()?;
        let Some(slot) = (plugin as usize).checked_sub(1).and_then(|i| slots.get_mut(i)) else { return Some(None); };
        if !slot.attempted {
            slot.attempted = true;
            if let Some(info) = &slot.spec.info {
                let disabled = slot.spec.disabled || BlockKey::of(info).as_ref().is_some_and(key_blocked);
                if !disabled {
                    match load(info, sample_rate) {
                        Ok(instance) => {
                            if let Some(saved) = &slot.spec.saved { instance.load_state(saved); }
                            for (i, &value) in slot.spec.values.iter().enumerate() {
                                instance.set_param(i, value);
                            }
                            slot.instance = Some(instance);
                        }
                        Err(error) => {
                            tracing::warn!(plugin = %info.name, %error, "offline plug-in not loaded");
                            if slot.spec.required { slot.failure = Some(format!("Plug-in '{}' could not be loaded for export: {error}", info.name)); }
                        },
                    }
                }
            }
        }
        Some(slot.instance.as_ref().map(Instance::processor))
    })
}

/// Never report successful audio that silently fell back to dry after a previously working
/// hosted effect failed in the private exporter. Deliberately disabled effects remain dry.
pub(crate) fn offline_failure() -> Option<String> {
    OFFLINE_RACK.with(|rack| {
        let rack = rack.borrow();
        rack.as_ref()?.iter().find_map(|slot| {
            slot.failure.clone().or_else(|| {
                slot.instance
                    .as_ref()
                    .filter(|instance| instance.crashed())?;
                Some(format!(
                    "Plug-in '{}' failed during export",
                    slot.spec.info.as_ref()?.name
                ))
            })
        })
    })
}

/// A hosted plug-in as the engine's effect: the engine's trait on the host's processor.
struct Hosted(host::Processor);

impl BlockEffect for Hosted {
    fn set_param(&mut self, index: usize, norm: f32) {
        self.0.set_param_norm(index, norm);
    }

    fn process(&mut self, in_l: &[f32], in_r: &[f32], out_l: &mut [f32], out_r: &mut [f32]) {
        // The plug-in works in place.
        out_l.copy_from_slice(in_l);
        out_r.copy_from_slice(in_r);
        self.0.process(out_l, out_r);
    }

    fn set_position(&mut self, pos: &prowave_engine::HostPosition) {
        self.0.set_position(&host::SongPosition {
            playing: pos.playing,
            recording: pos.recording,
            beat: pos.beat,
            seconds: pos.seconds,
            tempo: pos.tempo,
            sig_num: pos.sig_num,
            sig_den: pos.sig_den,
            bar_start: pos.bar_start,
            bar_number: pos.bar_number,
            cycle: pos.cycle,
        });
    }

    fn latency_samples(&self) -> usize {
        self.0.latency_samples()
    }

    fn reset(&mut self) {
        self.0.reset();
    }

    /// A hosted plug-in keeps its own settings; only automation moves them.
    fn takes_settings(&self) -> bool {
        false
    }

    fn boxed_clone(&self) -> Option<Box<dyn BlockEffect>> {
        Some(Box::new(Hosted(self.0.clone())))
    }

    fn set_offline(&mut self, offline: bool) {
        self.0.set_offline(offline);
    }
}

/// Puts `info` in the rack, with the state a project file had for it, and returns its number
/// for an `Insert`. The plug-in is loaded when the engine first plays it.
pub fn add(info: &PluginInfo, saved: Option<Vec<u8>>) -> u32 {
    let mut rack = rack();
    rack.slots.push(Slot {
        block_key: BlockKey::of(info),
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
    if let Some(local) = OFFLINE_RACK.with(|rack| {
        rack.borrow().as_ref().map(|slots| {
            (plugin as usize)
                .checked_sub(1)
                .and_then(|i| slots.get(i))
                .and_then(|slot| slot.instance.clone())
        })
    }) {
        return local;
    }
    let rack = rack();
    let slot = rack.slots.get((plugin as usize).checked_sub(1)?)?;
    if slot.blocked(&rack.blocks) {
        return None;
    }
    slot.instance.clone()
}

/// The exhaustive editor test loads every integrated effect, one at a time. Release its test
/// instance after each case, without touching other tests' rack slots.
#[cfg(test)]
pub(crate) fn release_test_instance(plugin: u32) {
    with_slot(plugin, |slot| slot.instance = None);
}

/// Why plug-in `plugin` could not be loaded, if it could not.
pub fn error(plugin: u32) -> Option<String> {
    if blocked(plugin) {
        return Some(crate::i18n::tr("Disabled in Plugin Manager").to_string());
    }
    with_slot(plugin, |slot| slot.error.clone()).flatten()
}

/// The plug-in's state for a project file: from the plug-in when it is loaded, else what the
/// project file it came from had.
pub fn state(plugin: u32) -> Option<Vec<u8>> {
    // A plug-in that crashed has no answer: what was last put aside stands in.
    let (instance, saved) = {
        let rack = rack();
        let slot = rack.slots.get((plugin as usize).checked_sub(1)?)?;
        let instance = (!slot.blocked(&rack.blocks))
            .then(|| slot.instance.clone())
            .flatten();
        (instance, slot.saved.clone())
    };
    instance.and_then(|i| i.save_state()).or(saved)
}

/// The delay plug-in `plugin` puts on the sound, in samples: its own and the block the engine
/// feeds it in (the block counts before the plug-in is loaded, and when it cannot be).
pub fn latency_samples(plugin: u32) -> usize {
    let own = instance(plugin).map_or(0, |i| i.latency_samples());
    PLUGIN_BLOCK + own
}

/// Plug-in `plugin` as an effect the engine can run at `sample_rate`, loading it the first time
/// (and again, keeping its settings, when the sample rate changed). A plug-in that cannot be
/// loaded gives an effect that passes the sound through.
pub fn fx(plugin: u32, bypass: bool, sample_rate: f32) -> Fx {
    if let Some(local) = offline_processor(plugin, sample_rate) {
        return effect_from_processor(local, bypass, sample_rate);
    }
    let loaded = {
        let mut rack = rack();
        let at = (plugin as usize).checked_sub(1);
        // Recompute just before creating a chain in case a previously missing path has become
        // a real file or symlink since that project was opened.
        if let Some(slot) = at.and_then(|i| rack.slots.get_mut(i)) {
            slot.block_key = BlockKey::of(&slot.info);
        }
        let disabled = at
            .and_then(|i| rack.slots.get(i))
            .is_some_and(|slot| slot.blocked(&rack.blocks));
        at.and_then(|i| rack.slots.get_mut(i)).and_then(|slot| {
            if disabled {
                retire(slot);
                return None;
            }
            if slot.instance.is_none() || slot.rate != sample_rate {
                let state = match &slot.instance {
                    Some(old) => old.save_state(),
                    None => slot.saved.clone(),
                };
                match load(&slot.info, sample_rate) {
                    Ok(instance) => {
                        if let Some(state) = &state {
                            instance.load_state(state);
                        }
                        slot.instance = Some(instance);
                        slot.error = None;
                    }
                    Err(error) => {
                        tracing::warn!(plugin = %slot.info.name, %error, "plug-in not loaded");
                        slot.instance = None;
                        slot.saved = state;
                        slot.error = Some(error.to_string());
                    }
                }
                slot.rate = sample_rate;
            }
            slot.instance.as_ref().map(Instance::processor)
        })
    };
    effect_from_processor(loaded, bypass, sample_rate)
}

fn effect_from_processor(loaded: Option<host::Processor>, bypass: bool, sample_rate: f32) -> Fx {
    let mut fx = Fx::new(
        prowave_engine::FxKind::Plugin,
        [0.0; prowave_engine::MAX_FX_PARAMS],
        bypass,
        sample_rate,
    );
    if let Some(processor) = loaded {
        fx.set_plugin(Box::new(Hosted(processor)));
    }
    fx
}

/// Loads a plug-in in a process of its own, started from this program (`main` hands such a
/// start to the host first thing), so that a plug-in that crashes while playing takes its
/// process with it and not Pro Wave. Tests have no app program to start: they load in-process.
fn load(info: &PluginInfo, sample_rate: f32) -> Result<Instance, host::Error> {
    let rate = f64::from(sample_rate);
    #[cfg(not(test))]
    if let Ok(program) = std::env::current_exe() {
        return host::load_sandboxed(info, rate, PLUGIN_BLOCK, &program);
    }
    host::load(info, rate, PLUGIN_BLOCK)
}

/// How often a running plug-in's state is put aside, so that one that crashes can be loaded
/// again with nearly the settings it had.
const KEEP_STATE_EVERY: std::time::Duration = std::time::Duration::from_secs(5);
/// How often the missing plug-ins are looked for again (see [`retry_missing`]).
const RETRY_EVERY: std::time::Duration = std::time::Duration::from_secs(1);

/// Whether `every` has passed since `last` last said yes; a yes starts the wait again.
fn due(last: &Mutex<Option<std::time::Instant>>, every: std::time::Duration) -> bool {
    last.lock().is_ok_and(|mut last| {
        let due = last.is_none_or(|at| at.elapsed() >= every);
        if due {
            *last = Some(std::time::Instant::now());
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
    // The exported project and its settings are an immutable snapshot, not subject to changes
    // in the live rack while the user continues editing.
    if OFFLINE_RACK.with(|rack| rack.borrow().is_some()) {
        0
    } else {
        rack().revision
    }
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
    static LAST_KEPT: Mutex<Option<std::time::Instant>> = Mutex::new(None);
    static LAST_RETRY: Mutex<Option<std::time::Instant>> = Mutex::new(None);
    if due(&LAST_RETRY, RETRY_EVERY) {
        retry_missing();
    }
    let instances: Vec<(usize, Instance)> = {
        let mut rack = rack();
        rack.retire_blocked();
        rack.slots
            .iter()
            .enumerate()
            .filter_map(|(i, slot)| Some((i, slot.instance.clone()?)))
            .collect()
    };
    for (_, instance) in &instances {
        instance.idle();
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
    instance(plugin).as_ref().is_some_and(Instance::crashed)
}

/// A new place in the rack for the plug-in of `plugin`, with the state last put aside for it:
/// the number to put in the `Insert` instead, which makes the engine load it afresh. This is
/// how a plug-in that crashed is started again.
pub fn again(plugin: u32) -> Option<u32> {
    let (info, saved) = with_slot(plugin, |slot| (slot.info.clone(), slot.saved.clone()))?;
    Some(add(&info, saved))
}

/// The model file the NAM player `plugin` names.
pub fn nam_model(plugin: u32) -> Option<std::path::PathBuf> {
    host::nam_model(&state(plugin)?)
}

/// Loads the model at `path` into the NAM player `plugin`. Returns whether it could be read.
pub fn load_nam_model(plugin: u32, path: &std::path::Path) -> bool {
    let Some(instance) = instance(plugin) else {
        return false;
    };
    let Some(state) = host::nam_state(instance.save_state().as_deref(), path) else {
        return false;
    };
    if !instance.load_state(&state) {
        return false;
    }
    let mut rack = rack();
    if let Some(slot) = rack.slots.get_mut(plugin.wrapping_sub(1) as usize) {
        slot.saved = Some(state);
    }
    // The engine reads the new delay at its next rebuild.
    rack.revision += 1;
    rack.wake();
    true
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
    let rack = rack();
    rack.slots
        .iter()
        .filter(|slot| !slot.blocked(&rack.blocks))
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

/// The installed plug-ins found so far, sorted by vendor and name.
pub fn catalog() -> Vec<PluginInfo> {
    let rack = rack();
    rack.catalog
        .iter()
        .filter(|info| !rack.blocks.blocked_info(info))
        .cloned()
        .collect()
}

/// The manager also shows disabled libraries, so users can re-enable them.
pub(crate) fn manager_catalog() -> Vec<PluginInfo> {
    rack().catalog.clone()
}

pub(crate) fn manager_unlisted_libraries() -> Vec<BlockKey> {
    rack().unlisted_libraries()
}

pub fn scan_status() -> Scan {
    rack().scan
}

/// The available catalog entry for an imported plug-in ID (e.g. Logic's Audio Units).
/// Disabled entries are deliberately not offered for an imported project.
pub fn find(format: Format, id: &str) -> Option<PluginInfo> {
    let rack = rack();
    rack.catalog
        .iter()
        .find(|info| info.format == format && info.id == id && !rack.blocks.blocked_info(info))
        .cloned()
}

/// Resolve a saved plug-in without substituting a duplicate class from a different library
/// over a locally disabled reference. Missing plug-ins retain their metadata and saved state.
pub(crate) fn resolve_saved(saved: PluginInfo) -> PluginInfo {
    let rack = rack();
    if rack.blocks.blocked_info(&saved) {
        return saved;
    }
    let matching = |info: &&PluginInfo| info.format == saved.format && info.id == saved.id;
    rack.catalog
        .iter()
        .filter(matching)
        .find(|info| info.path == saved.path)
        .or_else(|| {
            rack.catalog
                .iter()
                .filter(matching)
                .find(|info| !rack.blocks.blocked_info(info))
        })
        .cloned()
        .unwrap_or(saved)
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

/// One line of the scan's output and of the cache: tabs and line ends in a name become spaces.
fn field(text: &str) -> String {
    text.replace(['\t', '\n', '\r'], " ")
}

fn plugin_line(info: &PluginInfo) -> String {
    format!(
        "plugin\t{}\t{}\t{}",
        field(&info.id),
        field(&info.name),
        field(&info.vendor)
    )
}

fn parse_plugin_line(line: &str, format: Format, path: &Path) -> Option<PluginInfo> {
    let mut parts = line.split('\t');
    if parts.next() != Some("plugin") {
        return None;
    }
    Some(PluginInfo {
        format,
        id: parts.next()?.to_string(),
        name: parts.next()?.to_string(),
        vendor: parts.next().unwrap_or_default().to_string(),
        path: path.to_path_buf(),
    })
}

/// The scanning child process: when the arguments are `--scan-plugin <format> <path>`, lists
/// that file's plug-ins on standard output and returns true (the caller then exits).
pub fn run_scan_if_requested(args: &[std::ffi::OsString]) -> bool {
    let Some(at) = args.iter().position(|a| a == SCAN_ARG) else {
        return false;
    };
    let format = args
        .get(at + 1)
        .and_then(|f| Format::from_name(&f.to_string_lossy()));
    if let (Some(format), Some(path)) = (format, args.get(at + 2)) {
        if library_blocked(format, Path::new(path)) {
            return true;
        }
        match host::scan_file(format, Path::new(path)) {
            Ok(found) => {
                for info in &found {
                    println!("{}", plugin_line(info));
                }
                println!("done");
            }
            Err(error) => eprintln!("{error}"),
        }
    }
    true
}

/// One scanned file as the cache keeps it.
#[derive(Clone, Debug, PartialEq)]
struct Scanned {
    format: Format,
    path: PathBuf,
    stamp: u64,
    plugins: Vec<PluginInfo>,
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

fn plan(known: &[Scanned], on_disk: &[Found], rescan_all: bool) -> Plan {
    let scan = on_disk
        .iter()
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

/// Retry previously failed files on a subsequent scan even if they have not changed, but never
/// execute a deliberately disabled or quarantined file, even during a forced Rescan.
fn plan_with_blocks(
    known: &[Scanned],
    on_disk: &[Found],
    rescan_all: bool,
    blocks: &blocks::Store,
) -> Plan {
    let mut planned = plan(known, on_disk, rescan_all);
    for file in on_disk {
        if BlockKey::library(file.format, &file.path).is_some_and(|key| blocks.failures(&key) > 0)
            && !planned.scan.contains(file)
        {
            planned.scan.push(file.clone());
        }
    }
    planned.scan.retain(|file| {
        !BlockKey::library(file.format, &file.path).is_some_and(|key| blocks.blocked(&key))
    });
    planned
}

fn cache_text(files: &[Scanned]) -> String {
    let mut out = String::new();
    for file in files {
        out.push_str(&format!(
            "file\t{}\t{}\t{}\n",
            file.format.name(),
            file.stamp,
            field(&file.path.to_string_lossy())
        ));
        for info in &file.plugins {
            out.push_str(&plugin_line(info));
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
            if let Some(info) = parse_plugin_line(line, file.format, &file.path) {
                file.plugins.push(info);
            }
        }
    }
    files
}

#[cfg(not(test))]
fn cache_file() -> Option<PathBuf> {
    Some(crate::recent_files::config_dir()?.join("plugins.txt"))
}

/// The cache of the last scan, as far as it reads. Tests never touch the configuration folder.
#[cfg(not(test))]
fn read_cache() -> Vec<Scanned> {
    cache_file()
        .and_then(|file| std::fs::read_to_string(file).ok())
        .map(|text| parse_cache(&text))
        .unwrap_or_default()
}

#[cfg(test)]
fn read_cache() -> Vec<Scanned> {
    Vec::new()
}

/// The CLAP and VST3 files on disk now, with their stamps. Audio Units are not files.
#[cfg(not(test))]
fn on_disk_files() -> Vec<Found> {
    [Format::Clap, Format::Vst3, Format::Lv2]
        .into_iter()
        .flat_map(|format| {
            host::installed(format).into_iter().map(move |path| Found {
                format,
                stamp: host::file_stamp(format, &path),
                path,
            })
        })
        .collect()
}

/// Lists one file's plug-ins in a child process. A crash, a refusal or a file that takes
/// longer than [`SCAN_TIMEOUT`] gives no plug-ins.
#[cfg(not(test))]
fn scan_in_child(format: Format, path: &Path) -> Result<Vec<PluginInfo>, String> {
    use std::io::Read;
    use std::process::{Command, Stdio};
    const MAX_OUTPUT: u64 = 8 * 1024 * 1024;
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let mut child = Command::new(exe)
        .arg(SCAN_ARG)
        .arg(format.name())
        .arg(path)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| e.to_string())?;
    let Some(stdout) = child.stdout.take() else {
        let _ = child.kill();
        let _ = child.wait();
        return Err("no scan output pipe".into());
    };
    // Bounded output, and a timed receive instead of joining a pipe reader whose descriptor
    // could have been inherited by a grandchild left behind by a crashing plug-in.
    let (send, receive) = std::sync::mpsc::sync_channel(1);
    std::thread::spawn(move || {
        let mut bytes = Vec::new();
        let read = stdout.take(MAX_OUTPUT + 1).read_to_end(&mut bytes);
        let result = read.map_err(|e| e.to_string()).and_then(|_| {
            if bytes.len() as u64 > MAX_OUTPUT {
                return Err("too much scan output".into());
            }
            String::from_utf8(bytes).map_err(|e| e.to_string())
        });
        let _ = send.send(result);
    });
    let started = std::time::Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if started.elapsed() < SCAN_TIMEOUT => {
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("plug-in scan timed out".into());
            }
        }
    };
    let text = receive
        .recv_timeout(SCAN_TIMEOUT.saturating_sub(started.elapsed()))
        .map_err(|_| "plug-in scan output timed out")??;
    // Without a successful exit and last line the child did not finish, so no partial list is
    // trusted. A successfully scanned instrument-only file may legitimately yield zero effects.
    if !status.success() || text.lines().last() != Some("done") {
        return Err("plug-in scan failed".into());
    }
    Ok(text
        .lines()
        .filter_map(|line| parse_plugin_line(line, format, path))
        .collect())
}

/// Starts the scan of the installed plug-ins on a background thread, unless one runs or (without
/// `again`) one has finished. Without `again` the cache of the last run is read here first, so
/// the menus list its plug-ins at once. With `again`, every file is scanned anew (the Plug-in
/// Manager's Rescan), and the catalog stays as it is until each file is done.
pub fn scan(again: bool) {
    {
        let mut rack = rack();
        // Integrated effects are part of this executable. They must be present in the picker
        // immediately, even while the platform's installed plug-ins are being scanned.
        if !rack
            .audio_units
            .iter()
            .any(|info| info.format == Format::Bundled)
        {
            rack.audio_units.extend(host::bundled_effects());
            rack.rebuild();
        }
        match rack.scan {
            Scan::Running(..) => return,
            Scan::Done if !again => return,
            _ => rack.scan = Scan::Running(0, 0),
        }
    }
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
    #[cfg(test)]
    {
        rack().scan = Scan::Done;
    }
    #[cfg(not(test))]
    std::thread::spawn(move || run_scan(again));
}

/// The scan on its thread: the plug-in files on disk that are new or changed since the cache was
/// written are listed in child processes, and the catalog follows as each one is done. The
/// cache is written at the end, without the files that are gone.
#[cfg(not(test))]
fn run_scan(again: bool) {
    let found = on_disk_files();
    let plan = {
        let rack = rack();
        plan_with_blocks(&rack.files, &found, again, &rack.blocks)
    };
    // Audio Units come from the system's own list: no plug-in code runs.
    let mut audio_units = host::scan_audio_units();
    audio_units.extend(host::bundled_effects());
    {
        let mut rack = rack();
        rack.audio_units = audio_units;
        rack.files
            .retain(|f| !plan.forget.contains(&(f.format, f.path.clone())));
        rack.rebuild();
    }
    let total = plan.scan.len();
    for (done, file) in plan.scan.into_iter().enumerate() {
        // A manual choice can arrive after this scan was planned. Honour it before launch.
        if library_blocked(file.format, &file.path) {
            rack().scan = Scan::Running(done + 1, total);
            continue;
        }
        // Listed outside the rack's lock: a child process can take a while.
        let result = scan_in_child(file.format, &file.path);
        let mut rack = rack();
        if let Some(key) = BlockKey::library(file.format, &file.path) {
            if rack.blocks.scanned(key, result.is_ok()) {
                rack.generation += 1;
                rack.revision += 1;
            }
        }
        match result {
            Ok(plugins) => {
                let entry = Scanned {
                    format: file.format,
                    path: file.path,
                    stamp: file.stamp,
                    plugins,
                };
                match rack
                    .files
                    .iter()
                    .position(|f| f.format == entry.format && f.path == entry.path)
                {
                    Some(at) => rack.files[at] = entry,
                    None => rack.files.push(entry),
                }
            }
            Err(error) => {
                tracing::warn!(file = %file.path.display(), %error, "plug-in scan failed")
            }
        }
        rack.rebuild();
        rack.wake();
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

    #[test]
    fn offline_effect_instances_do_not_share_mutable_state_with_live_or_other_inserts() {
        let info = host::bundled_effects()
            .into_iter()
            .find(|i| i.id == "gx:delay")
            .unwrap();
        let live_id = add(&info, None);
        let live_fx = fx(live_id, false, 48_000.0);
        let live = instance(live_id).unwrap();
        assert!(!live.params().is_empty());
        live.set_param(0, 0.21);
        let before = live.param(0);
        let mut project = crate::model::Project::empty();
        project.tracks[0].inserts = vec![
            crate::model::Insert::new_hosted(live_id),
            crate::model::Insert::new_hosted(live_id),
        ];
        let snapshot = OfflinePlugins::capture(&mut project);
        let a = project.tracks[0].inserts[0].hosted;
        let b = project.tracks[0].inserts[1].hosted;
        assert_ne!(a, b);
        snapshot.with(|| {
            let _a = fx(a, false, 48_000.0);
            let _b = fx(b, false, 48_000.0);
            let first = instance(a).unwrap();
            let second = instance(b).unwrap();
            assert!((first.param(0) - before).abs() < 1e-5);
            assert!((second.param(0) - before).abs() < 1e-5);
            first.set_param(0, 0.81);
            assert!((first.param(0) - before).abs() > 0.01);
            assert!((second.param(0) - before).abs() < 1e-5);
            assert!((live.param(0) - before).abs() < 1e-5);
        });
        assert!((live.param(0) - before).abs() < 1e-5);
        // A second stem starts again from the exact captured parameters, not the first stem's.
        snapshot.with(|| {
            let _fx = fx(a, false, 48_000.0);
            assert!((instance(a).unwrap().param(0) - before).abs() < 1e-5);
        });
        drop(live_fx);
        drop(live);
        release_test_instance(live_id);
    }

    #[test]
    fn a_plugin_that_is_not_installed_passes_the_sound_and_keeps_its_state() {
        let mut missing = info("Missing");
        missing.path = PathBuf::from("/nonexistent/missing.clap");
        let plugin = add(&missing, Some(vec![1, 2, 3]));
        assert_eq!(name(plugin), "Missing");
        let mut fx = fx(plugin, false, 48_000.0);
        // Without its plug-in the slot passes the sound, one block late like a loaded one.
        let last = (0..=PLUGIN_BLOCK).map(|_| fx.process(0.5, -0.5)).last();
        assert_eq!(last, Some((0.5, -0.5)));
        assert_eq!(fx.latency_samples(), PLUGIN_BLOCK);
        assert!(error(plugin).is_some());
        assert!(instance(plugin).is_none());
        assert_eq!(
            state(plugin),
            Some(vec![1, 2, 3]),
            "saving keeps what was loaded"
        );
        assert_eq!(latency_samples(plugin), PLUGIN_BLOCK);
    }

    #[test]
    fn an_unknown_number_is_a_plain_plug_in() {
        assert_eq!(name(0), "Plug-in");
        assert_eq!(name(u32::MAX), "Plug-in");
        assert!(info_of_none());
    }

    fn info_of_none() -> bool {
        super::info(u32::MAX).is_none() && state(0).is_none()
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

    /// A rack as the app has it after a scan: the given slots and the catalog they are built from.
    fn rack_with(slots: Vec<Slot>, catalog: Vec<PluginInfo>) -> Rack {
        Rack {
            slots,
            catalog,
            scan: Scan::Done,
            ..Rack::default()
        }
    }

    fn slot_for(info: PluginInfo, error: Option<&str>) -> Slot {
        Slot {
            block_key: BlockKey::of(&info),
            info,
            name: "Test",
            instance: None,
            rate: 0.0,
            saved: Some(vec![9]),
            error: error.map(str::to_string),
            checked: None,
        }
    }

    #[test]
    fn forced_scans_never_execute_blocked_files_and_retry_previous_failures() {
        let disabled = found(Format::Vst3, "/plug-ins/disabled.vst3", 1);
        let retry = found(Format::Clap, "/plug-ins/retry.clap", 7);
        let builtin = host::bundled_effects().into_iter().next().unwrap();
        let mut blocks = blocks::Store::default();
        let key = BlockKey::library(disabled.format, &disabled.path).unwrap();
        blocks.set(key.clone(), "Disabled".into(), true).unwrap();
        let retry_key = BlockKey::library(retry.format, &retry.path).unwrap();
        blocks.scanned(retry_key.clone(), false);
        let known = vec![cached(
            retry.format,
            retry.path.to_str().unwrap(),
            retry.stamp,
            Vec::new(),
        )];
        let disk = [disabled.clone(), retry.clone()];
        let selected = plan_with_blocks(&known, &disk, true, &blocks);
        assert_eq!(selected.scan, vec![retry.clone()]);
        assert_eq!(
            plan_with_blocks(&known, &disk, false, &blocks).scan,
            vec![retry.clone()]
        );
        assert!(!blocks.blocked_info(&builtin));
        blocks.scanned(retry_key.clone(), false);
        assert!(blocks.scanned(retry_key.clone(), false));
        assert!(plan_with_blocks(&known, &disk, true, &blocks)
            .scan
            .is_empty());
        blocks.set(key, "Disabled".into(), false).unwrap();
        assert_eq!(
            plan_with_blocks(&known, &disk, true, &blocks).scan,
            vec![disabled]
        );
        blocks.set(retry_key, "Retry".into(), false).unwrap();
        assert_eq!(plan_with_blocks(&known, &disk, true, &blocks).scan.len(), 2);
    }

    #[test]
    fn manager_can_block_instrument_libraries_and_failures_without_effect_classes() {
        let mut rack = Rack::default();
        rack.files.push(cached(
            Format::Vst3,
            "/plug-ins/instrument.vst3",
            42,
            Vec::new(),
        ));
        let failed = BlockKey::library(Format::Clap, Path::new("/plug-ins/failed.clap")).unwrap();
        rack.blocks.scanned(failed, false);
        rack.files.push(cached(
            Format::Clap,
            "/plug-ins/test.clap",
            7,
            vec![info("Effect")],
        ));
        rack.rebuild();
        let unlisted = rack.unlisted_libraries();
        assert_eq!(unlisted.len(), 2);
        assert!(unlisted
            .iter()
            .any(|key| key.display_name() == "instrument.vst3"));
        assert!(unlisted
            .iter()
            .any(|key| key.display_name() == "failed.clap"));
        assert_eq!(
            rack.catalog.len(),
            1,
            "libraries without effects never enter the insert picker"
        );
    }

    #[test]
    fn blocked_slots_pass_through_without_loading_and_keep_project_state() {
        let mut missing = info("Blocked Effect Test");
        missing.path = "/nonexistent/prowave-blocked-effect-test.clap".into();
        let plugin = add(&missing, Some(vec![1, 2, 3]));
        let key = BlockKey::of(&missing).unwrap();
        set_blocked(key.clone(), missing.name.clone(), true).unwrap();
        assert!(library_blocked(missing.format, &missing.path));
        let mut fx = fx(plugin, false, 48_000.0);
        assert_eq!(
            (0..=PLUGIN_BLOCK).map(|_| fx.process(0.5, -0.5)).last(),
            Some((0.5, -0.5))
        );
        assert!(instance(plugin).is_none());
        assert_eq!(
            error(plugin).as_deref(),
            Some(crate::i18n::tr("Disabled in Plugin Manager"))
        );
        assert_eq!(state(plugin), Some(vec![1, 2, 3]));
        assert!(
            with_slot(plugin, |slot| slot.error.is_none()).unwrap(),
            "native load was not attempted"
        );
        let saved = resolve_saved(missing.clone());
        assert_eq!(saved, missing);
        set_blocked(key, missing.name.clone(), false).unwrap();
        assert!(!blocked(plugin));
        // A re-enabled slot again attempts its ordinary load and still keeps the saved state.
        let _ = super::fx(plugin, false, 48_000.0);
        assert!(with_slot(plugin, |slot| slot.error.is_some()).unwrap());
        assert_eq!(state(plugin), Some(vec![1, 2, 3]));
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
        let plan = plan(&known, &on_disk, false);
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
    fn a_rescan_lists_every_file_again_and_still_forgets_removed_ones() {
        let known = vec![
            cached(Format::Clap, "/plug-ins/a.clap", 1, vec![info("A")]),
            cached(Format::Clap, "/plug-ins/b.clap", 2, vec![info("B")]),
        ];
        let on_disk = vec![found(Format::Clap, "/plug-ins/a.clap", 1)];
        let plan = plan(&known, &on_disk, true);
        assert_eq!(plan.scan, on_disk);
        assert_eq!(
            plan.forget,
            vec![(Format::Clap, PathBuf::from("/plug-ins/b.clap"))]
        );
    }

    #[test]
    fn an_empty_cache_and_an_empty_folder_plan_nothing() {
        assert_eq!(plan(&[], &[], false), Plan::default());
    }

    #[test]
    fn the_catalog_lists_the_cache_and_the_audio_units_and_counts_its_changes() {
        let mut rack = Rack {
            scan: Scan::Running(0, 2),
            ..Rack::default()
        };
        rack.files = vec![cached(
            Format::Clap,
            "/plug-ins/a.clap",
            1,
            vec![info("Zed")],
        )];
        rack.rebuild();
        assert_eq!(rack.catalog.len(), 1, "the cache is listed before any scan");
        let generation = rack.generation;
        rack.rebuild();
        assert_eq!(rack.generation, generation, "no change, no new generation");
        rack.audio_units = vec![info("Alpha")];
        rack.rebuild();
        assert_eq!(rack.generation, generation + 1);
        let names: Vec<&str> = rack.catalog.iter().map(|i| i.name.as_str()).collect();
        assert_eq!(names, ["Alpha", "Zed"], "sorted by name within a vendor");
    }

    #[test]
    fn a_plug_in_is_missing_only_after_the_scan_and_when_it_is_not_installed() {
        let missing = info("Missing");
        let mut rack = rack_with(vec![slot_for(missing.clone(), Some("no file"))], Vec::new());
        assert!(rack.is_missing(&rack.slots[0]));
        rack.scan = Scan::Running(1, 3);
        assert!(
            !rack.is_missing(&rack.slots[0]),
            "not yet: the scan may still find it"
        );
        rack.scan = Scan::Done;
        rack.catalog = vec![missing.clone()];
        assert!(!rack.is_missing(&rack.slots[0]), "listed: installed");
        rack.catalog.clear();
        rack.slots[0].error = None;
        assert!(
            !rack.is_missing(&rack.slots[0]),
            "a plug-in that loads is not missing"
        );
    }

    #[test]
    fn a_plug_in_whose_file_is_still_there_is_not_missing() {
        // The crate's own manifest is a file that is certainly there.
        let mut here = info("Here");
        here.path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
        let rack = rack_with(vec![slot_for(here, Some("not listed"))], Vec::new());
        assert!(!rack.is_missing(&rack.slots[0]));
    }

    #[test]
    fn a_missing_plug_in_is_found_again_once_and_loaded_with_its_state() {
        let mut rack = rack_with(vec![slot_for(info("Back"), Some("no file"))], Vec::new());
        rack.retry();
        assert_eq!(rack.revision, 0, "still not installed: nothing to rebuild");
        assert!(rack.slots[0].error.is_some());

        // Reinstalled: the catalog lists it and the next look takes it over.
        let mut back = info("Back");
        back.path = PathBuf::from("/plug-ins/reinstalled.clap");
        rack.catalog = vec![back.clone()];
        rack.generation = 1;
        rack.retry();
        assert_eq!(rack.revision, 1, "the engine must rebuild its chains");
        assert!(rack.slots[0].error.is_none());
        assert_eq!(rack.slots[0].info, back, "the installed entry is used");
        assert_eq!(
            rack.slots[0].saved,
            Some(vec![9]),
            "the state from the project is kept for the load"
        );

        // Loading failed again (it is in the catalog but would not start): no retry at the same
        // catalog, so no rebuild loop.
        rack.slots[0].error = Some("would not start".into());
        rack.retry();
        assert_eq!(rack.revision, 1);
        // A new catalog gives it another try.
        rack.generation = 2;
        rack.retry();
        assert_eq!(rack.revision, 2);
    }

    #[test]
    fn a_plug_in_that_is_loaded_is_never_retried() {
        let mut rack = rack_with(vec![slot_for(info("Loaded"), None)], vec![info("Loaded")]);
        rack.retry();
        assert_eq!(rack.revision, 0);
    }
}
