//! The effects built into Pro Wave from C++ sources (`prowave-amps`): Guitarix's units and
//! cabinets, and Neural Amp Modeler. They are hosted like any plug-in, but in this process:
//! they are part of the program, and a process each would cost memory for nothing.

use crate::{
    Backend, BundledControl, ControlStyle, Error, Format, ParamInfo, PluginInfo, SongPosition,
};
use prowave_amps::{cabinet_names, Cabinet, Kind, NamModel, Unit, UNITS};
use std::cell::UnsafeCell;
use std::path::{Path, PathBuf};
use std::ptr::null_mut;
use std::sync::atomic::{AtomicPtr, AtomicU32, AtomicUsize, Ordering};
use std::sync::Mutex;

/// The id of the Neural Amp Modeler player.
pub const NAM_ID: &str = "nam";
const CAB_ID: &str = "gx:cabinet";
/// The first line of a saved state.
const HEADER: &str = "PW-AMPS 1";
/// The loudness "Normalize" brings a model to, in dB (as Neural Amp Modeler's own plug-in does).
const TARGET_DB: f32 = -18.0;

/// The state that makes the NAM player with state `current` load the model at `path`.
pub fn nam_state(current: Option<&[u8]>, path: &Path) -> Option<Vec<u8>> {
    let path = path.to_str().filter(|p| !p.contains('\n'))?;
    let values = current
        .and_then(|s| std::str::from_utf8(s).ok())
        .and_then(|s| s.split('\n').nth(1))
        .unwrap_or("");
    Some(format!("{HEADER}\n{values}\n{path}").into_bytes())
}

/// The model file a saved NAM state names.
pub fn nam_model(state: &[u8]) -> Option<PathBuf> {
    let path = std::str::from_utf8(state).ok()?.splitn(3, '\n').nth(2)?;
    (!path.is_empty()).then(|| PathBuf::from(path))
}

/// The menu group of a built-in Guitarix effect ("Preamp", "Distortion", …).
pub fn group(id: &str) -> &'static str {
    id.strip_prefix("gx:")
        .and_then(|key| UNITS.iter().find(|u| u.0 == key))
        .map_or("Effect", |u| u.2)
}

/// Every built-in effect. Loads nothing.
pub fn list() -> Vec<PluginInfo> {
    let info = |id: String, name: &str, vendor: &str| PluginInfo {
        format: Format::Bundled,
        id,
        name: name.to_string(),
        vendor: vendor.to_string(),
        path: PathBuf::new(),
    };
    let mut out = vec![
        info(NAM_ID.into(), "NAM Amp", "Neural Amp Modeler"),
        info(CAB_ID.into(), "GX Cabinet", "Guitarix"),
    ];
    out.extend(
        UNITS
            .iter()
            .map(|(key, name, _)| info(format!("gx:{key}"), name, "Guitarix")),
    );
    out
}

/// One control: its range, and how a position 0..=1 becomes its value.
struct Control {
    name: String,
    min: f32,
    max: f32,
    default: f32,
    kind: Kind,
    log: bool,
}

impl Control {
    fn new(name: &str, min: f32, max: f32, default: f32, kind: Kind) -> Self {
        Self {
            name: name.into(),
            min,
            max,
            default,
            kind,
            log: false,
        }
    }

    fn value(&self, norm: f32) -> f32 {
        let t = norm.clamp(0.0, 1.0);
        let v = if self.log && self.min > 0.0 {
            (self.min.ln() + (self.max.ln() - self.min.ln()) * t).exp()
        } else {
            self.min + (self.max - self.min) * t
        };
        match self.kind {
            Kind::Number => v,
            Kind::Whole => v.round(),
            Kind::Switch => f32::from(u8::from(t >= 0.5)),
        }
    }

    fn norm(&self, value: f32) -> f32 {
        let t = if self.log && self.min > 0.0 {
            (value.max(self.min).ln() - self.min.ln()) / (self.max.ln() - self.min.ln())
        } else {
            (value - self.min) / (self.max - self.min)
        };
        if t.is_finite() {
            t.clamp(0.0, 1.0)
        } else {
            0.0
        }
    }
}

enum Engine {
    Unit(Unit),
    Cabinet(Cabinet),
    Nam {
        model: Option<Box<NamModel>>,
        mono: Vec<f32>,
    },
}

struct Audio {
    engine: Engine,
    /// The positions the engine was last given.
    applied: Vec<f32>,
}

pub(crate) struct Bundled {
    controls: Vec<Control>,
    /// The positions (f32 bits), written by either thread.
    values: Vec<AtomicU32>,
    audio: UnsafeCell<Audio>,
    rate: u32,
    nam: bool,
    /// A model on its way to the audio thread, and one on its way back to be freed.
    incoming: AtomicPtr<NamModel>,
    outgoing: AtomicPtr<NamModel>,
    /// The loaded model's file and loudness, and the delay it adds.
    model_path: Mutex<Option<PathBuf>>,
    loudness: AtomicU32,
    latency: AtomicUsize,
}

/// Frees a model left in `slot` (main thread).
fn drain(slot: &AtomicPtr<NamModel>) {
    let old = slot.swap(null_mut(), Ordering::AcqRel);
    if !old.is_null() {
        // SAFETY: every pointer in these slots came from `Box::into_raw` and is taken once.
        drop(unsafe { Box::from_raw(old) });
    }
}

impl Drop for Bundled {
    fn drop(&mut self) {
        drain(&self.incoming);
        drain(&self.outgoing);
    }
}

pub(crate) fn load(id: &str, rate: f64, block: usize) -> Result<Bundled, Error> {
    let rate = rate.round() as u32;
    let failed = || Error::Refused("start");
    let number =
        |name: &str, min, max, default| Control::new(name, min, max, default, Kind::Number);
    let (engine, controls) = if id == NAM_ID {
        let controls = vec![
            number("Input (dB)", -20.0, 20.0, 0.0),
            number("Output (dB)", -40.0, 40.0, 0.0),
            Control::new("Normalize", 0.0, 1.0, 1.0, Kind::Switch),
        ];
        let engine = Engine::Nam {
            model: None,
            mono: vec![0.0; block],
        };
        (engine, controls)
    } else if id == CAB_ID {
        let last = cabinet_names().len().saturating_sub(1) as f32;
        let controls = vec![
            Control::new("Cabinet", 0.0, last, 0.0, Kind::Whole),
            number("Level (dB)", -30.0, 30.0, 0.0),
        ];
        (
            Engine::Cabinet(Cabinet::new(rate).ok_or_else(failed)?),
            controls,
        )
    } else {
        let key = id
            .strip_prefix("gx:")
            .filter(|k| UNITS.iter().any(|(u, ..)| u == k))
            .ok_or_else(|| Error::NotAPlugin(format!("no built-in effect {id}")))?;
        let unit = Unit::new(key, rate).ok_or_else(failed)?;
        let controls = unit
            .controls()
            .iter()
            .map(|c| Control {
                name: c.name.clone(),
                min: c.min,
                max: c.max,
                default: c.default,
                kind: c.kind,
                log: c.log,
            })
            .collect();
        (Engine::Unit(unit), controls)
    };
    let defaults: Vec<f32> = controls.iter().map(|c| c.norm(c.default)).collect();
    Ok(Bundled {
        values: defaults
            .iter()
            .map(|v| AtomicU32::new(v.to_bits()))
            .collect(),
        audio: UnsafeCell::new(Audio {
            engine,
            // The engine starts at its own defaults.
            applied: defaults,
        }),
        controls,
        rate,
        nam: id == NAM_ID,
        incoming: AtomicPtr::new(null_mut()),
        outgoing: AtomicPtr::new(null_mut()),
        model_path: Mutex::new(None),
        loudness: AtomicU32::new(TARGET_DB.to_bits()),
        latency: AtomicUsize::new(0),
    })
}

impl Bundled {
    fn position(&self, index: usize) -> f32 {
        self.values
            .get(index)
            .map_or(0.0, |v| f32::from_bits(v.load(Ordering::Relaxed)))
    }

    fn store(&self, index: usize, norm: f32) {
        if let Some(v) = self.values.get(index) {
            v.store(norm.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
        }
    }

    fn value(&self, index: usize) -> f32 {
        self.controls[index].value(self.position(index))
    }

    /// Reads `path` and hands the model to the audio thread. Main thread.
    fn load_model(&self, path: &Path) -> Result<(), String> {
        let model = NamModel::load(path, self.rate)?;
        self.latency.store(model.latency(), Ordering::Relaxed);
        let loudness = model.loudness().unwrap_or(TARGET_DB);
        self.loudness.store(loudness.to_bits(), Ordering::Relaxed);
        if let Ok(mut p) = self.model_path.lock() {
            *p = Some(path.to_path_buf());
        }
        drain(&self.outgoing);
        let waiting = self
            .incoming
            .swap(Box::into_raw(Box::new(model)), Ordering::AcqRel);
        if !waiting.is_null() {
            // SAFETY: as in `drain`; the audio thread never saw it.
            drop(unsafe { Box::from_raw(waiting) });
        }
        Ok(())
    }
}

/// Takes a new model, if one waits and the old one has somewhere to go. No allocation.
fn take_model(b: &Bundled, model: &mut Option<Box<NamModel>>) {
    if !b.outgoing.load(Ordering::Acquire).is_null() {
        return;
    }
    let new = b.incoming.swap(null_mut(), Ordering::AcqRel);
    if new.is_null() {
        return;
    }
    // SAFETY: from `Box::into_raw` in `load_model`, and now owned here alone.
    if let Some(old) = model.replace(unsafe { Box::from_raw(new) }) {
        b.outgoing.store(Box::into_raw(old), Ordering::Release);
    }
}

fn gain(db: f32) -> f32 {
    10f32.powf(db / 20.0)
}

impl Backend for Bundled {
    fn params(&self) -> Vec<ParamInfo> {
        self.controls
            .iter()
            .map(|c| ParamInfo {
                name: c.name.clone(),
                default: c.norm(c.default),
            })
            .collect()
    }

    fn main_param(&self, index: usize) -> f32 {
        self.position(index)
    }

    fn main_set_param(&self, index: usize, norm: f32) {
        self.store(index, norm);
    }

    fn main_text(&self, index: usize, norm: f32) -> String {
        let Some(c) = self.controls.get(index) else {
            return String::new();
        };
        let v = c.value(norm);
        if c.kind == Kind::Switch {
            return if v >= 0.5 { "On" } else { "Off" }.into();
        }
        if !self.nam && c.name == "Cabinet" && c.kind == Kind::Whole {
            if let Some(name) = cabinet_names().get(v as usize) {
                return name.clone();
            }
        }
        if c.kind == Kind::Whole {
            format!("{}", v as i64)
        } else if v.abs() >= 100.0 {
            format!("{v:.0}")
        } else {
            format!("{v:.2}")
        }
    }

    fn main_bundled_control(&self, index: usize) -> Option<BundledControl> {
        let c = self.controls.get(index)?;
        Some(BundledControl {
            style: match c.kind {
                Kind::Number => ControlStyle::Continuous,
                Kind::Whole => ControlStyle::Stepped,
                Kind::Switch => ControlStyle::Switch,
            },
            min: c.min,
            max: c.max,
            logarithmic: c.log,
        })
    }

    fn main_bundled_canonical(&self, index: usize, norm: f32) -> Option<f32> {
        let c = self.controls.get(index)?;
        Some(if c.kind == Kind::Number {
            norm
        } else {
            c.norm(c.value(norm))
        })
    }

    fn main_bundled_step(&self, index: usize, norm: f32, step: i32) -> Option<f32> {
        let c = self.controls.get(index)?;
        if c.kind != Kind::Whole {
            return None;
        }
        Some(c.norm((c.value(norm) + step as f32).clamp(c.min, c.max)))
    }

    fn main_latency(&self) -> usize {
        self.latency.load(Ordering::Relaxed)
    }

    fn main_save(&self) -> Option<Vec<u8>> {
        let values: Vec<String> = (0..self.values.len())
            .map(|i| self.position(i).to_string())
            .collect();
        let path = self.model_path.lock().ok().and_then(|p| p.clone());
        let path = path.as_deref().and_then(Path::to_str).unwrap_or("");
        Some(format!("{HEADER}\n{}\n{path}", values.join(" ")).into_bytes())
    }

    fn main_load(&self, state: &[u8]) -> bool {
        let Ok(text) = std::str::from_utf8(state) else {
            return false;
        };
        let mut lines = text.splitn(3, '\n');
        if lines.next() != Some(HEADER) {
            return false;
        }
        for (i, v) in lines.next().unwrap_or("").split(' ').enumerate() {
            if let Some(v) = v.parse::<f32>().ok().filter(|v| v.is_finite()) {
                self.store(i, v);
            }
        }
        match lines.next() {
            Some(path) if self.nam && !path.is_empty() => {
                if self.load_model(Path::new(path)).is_err() {
                    // The project keeps naming the file, so it loads once it is back.
                    if let Ok(mut p) = self.model_path.lock() {
                        // A model already playing stays the one the project names.
                        p.get_or_insert_with(|| PathBuf::from(path));
                    }
                    return false;
                }
                true
            }
            _ => true,
        }
    }

    fn process(
        &self,
        left: &mut [f32],
        right: &mut [f32],
        changes: &[(u32, f32)],
        _pos: &SongPosition,
    ) {
        for &(index, norm) in changes {
            self.store(index as usize, norm);
        }
        // SAFETY: only the audio thread reaches `audio` (`process` and `reset`).
        let audio = unsafe { &mut *self.audio.get() };
        if let Engine::Unit(unit) = &mut audio.engine {
            for (i, applied) in audio.applied.iter_mut().enumerate() {
                let now = self.position(i);
                if now != *applied {
                    *applied = now;
                    unit.set(i, self.controls[i].value(now));
                }
            }
        }
        match &mut audio.engine {
            Engine::Unit(unit) => unit.process(left, right),
            Engine::Cabinet(cab) => {
                cab.process(self.value(0).max(0.0) as usize, left, right);
                let level = gain(self.value(1));
                left.iter_mut()
                    .chain(right.iter_mut())
                    .for_each(|x| *x *= level);
            }
            Engine::Nam { model, mono } => {
                take_model(self, model);
                let Some(model) = model else {
                    return;
                };
                let n = left.len().min(right.len()).min(mono.len());
                let into = gain(self.value(0));
                for i in 0..n {
                    mono[i] = (left[i] + right[i]) * 0.5 * into;
                }
                model.process(&mut mono[..n]);
                let mut db = self.value(1);
                if self.value(2) >= 0.5 {
                    db += TARGET_DB - f32::from_bits(self.loudness.load(Ordering::Relaxed));
                }
                let out = gain(db);
                for i in 0..n {
                    let y = mono[i] * out;
                    let y = if y.is_finite() { y } else { 0.0 };
                    left[i] = y;
                    right[i] = y;
                }
            }
        }
    }

    fn reset(&self) {
        // SAFETY: as in `process`.
        let audio = unsafe { &mut *self.audio.get() };
        match &mut audio.engine {
            Engine::Unit(unit) => unit.clear(),
            Engine::Cabinet(cab) => cab.clear(),
            Engine::Nam { .. } => {}
        }
    }
}
