//! Guitarix's pedals, tube preamps, tone stacks and cabinets, and Neural Amp Modeler, built
//! from their C++ sources (see `NOTICE`). Logic Pro equivalent: Amp Designer and Pedalboard.
//!
//! Everything is made, and dropped, off the audio thread; `process` and `set` do not allocate.

use std::ffi::{c_char, c_void, CStr, CString};
use std::path::Path;
use std::ptr::NonNull;

mod names;
pub use names::UNITS;

extern "C" {
    fn pw_gx_count() -> i32;
    fn pw_gx_key(index: i32) -> *const c_char;
    fn pw_gx_new(index: i32, rate: u32) -> *mut c_void;
    fn pw_gx_free(unit: *mut c_void);
    fn pw_gx_name(unit: *mut c_void) -> *const c_char;
    fn pw_gx_params(unit: *mut c_void) -> i32;
    fn pw_gx_param(
        unit: *mut c_void,
        index: i32,
        min: *mut f32,
        max: *mut f32,
        def: *mut f32,
        kind: *mut i32,
        log: *mut i32,
    ) -> *const c_char;
    fn pw_gx_set(unit: *mut c_void, index: i32, value: f32);
    fn pw_gx_process(unit: *mut c_void, l: *mut f32, r: *mut f32, n: i32);
    fn pw_gx_clear(unit: *mut c_void);
    fn pw_cab_count() -> i32;
    fn pw_cab_name(index: i32) -> *const c_char;
    fn pw_cab_new(rate: u32) -> *mut c_void;
    fn pw_cab_free(cab: *mut c_void);
    fn pw_cab_process(cab: *mut c_void, which: i32, l: *mut f32, r: *mut f32, n: i32);
    fn pw_cab_clear(cab: *mut c_void);
    fn pw_nam_load(path: *const c_char, rate: u32, error: *mut c_char, len: i32) -> *mut c_void;
    fn pw_nam_free(model: *mut c_void);
    fn pw_nam_latency(model: *mut c_void) -> i32;
    fn pw_nam_loudness(model: *mut c_void) -> f32;
    fn pw_nam_process(model: *mut c_void, x: *mut f32, n: i32);
}

/// A C string that lives as long as the library, or as long as its unit.
fn text(ptr: *const c_char) -> String {
    if ptr.is_null() {
        return String::new();
    }
    // SAFETY: the bridge returns NUL-terminated strings, read before their owner can go.
    unsafe { CStr::from_ptr(ptr) }
        .to_string_lossy()
        .into_owned()
}

/// The names of the Guitarix units, as their source files are called.
pub fn unit_keys() -> Vec<String> {
    // SAFETY: a constant table.
    (0..unsafe { pw_gx_count() })
        // SAFETY: `i` is inside the table.
        .map(|i| text(unsafe { pw_gx_key(i) }))
        .collect()
}

/// The names of the speaker cabinets, in the order [`Cabinet::process`] counts them.
pub fn cabinet_names() -> Vec<String> {
    // SAFETY: a constant table.
    (0..unsafe { pw_cab_count() })
        // SAFETY: `i` is inside the table.
        .map(|i| text(unsafe { pw_cab_name(i) }))
        .collect()
}

/// What a control takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Number,
    Whole,
    Switch,
}

/// One control of a Guitarix unit.
#[derive(Clone, Debug, PartialEq)]
pub struct Control {
    pub name: String,
    pub min: f32,
    pub max: f32,
    pub default: f32,
    pub kind: Kind,
    pub log: bool,
}

/// One Guitarix unit at one sample rate, stereo in and out.
pub struct Unit {
    raw: NonNull<c_void>,
    name: String,
    controls: Vec<Control>,
}

// SAFETY: the unit owns all its state; `&mut self` keeps it to one thread at a time.
unsafe impl Send for Unit {}

impl Unit {
    /// The unit `key` (one of [`unit_keys`]) at `rate`. Allocates.
    pub fn new(key: &str, rate: u32) -> Option<Unit> {
        let index = unit_keys().iter().position(|k| k == key)? as i32;
        // SAFETY: the index is from the table; the rate is sensible.
        let raw = NonNull::new(unsafe { pw_gx_new(index, rate.clamp(8_000, 192_000)) })?;
        let u = raw.as_ptr();
        // SAFETY: `u` is a live unit.
        let controls = (0..unsafe { pw_gx_params(u) })
            .map(|i| {
                let (mut min, mut max, mut def) = (0.0, 0.0, 0.0);
                let (mut kind, mut log) = (0, 0);
                // SAFETY: `i` is below the unit's count; the outputs are valid places.
                let name = text(unsafe {
                    pw_gx_param(u, i, &mut min, &mut max, &mut def, &mut kind, &mut log)
                });
                Control {
                    name,
                    min,
                    max,
                    default: def,
                    kind: match kind {
                        1 => Kind::Whole,
                        2 => Kind::Switch,
                        _ => Kind::Number,
                    },
                    log: log != 0,
                }
            })
            .collect();
        // SAFETY: `u` is a live unit.
        let name = text(unsafe { pw_gx_name(u) });
        Some(Unit {
            raw,
            name,
            controls,
        })
    }

    /// Guitarix's own name for the unit (may be empty).
    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn controls(&self) -> &[Control] {
        &self.controls
    }

    /// Puts control `index` at `value`, kept in its range.
    pub fn set(&mut self, index: usize, value: f32) {
        let Some(c) = self.controls.get(index) else {
            return;
        };
        if value.is_finite() && c.min <= c.max {
            // SAFETY: a live unit and an index it has.
            unsafe { pw_gx_set(self.raw.as_ptr(), index as i32, value.clamp(c.min, c.max)) }
        }
    }

    pub fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        let n = left.len().min(right.len()) as i32;
        // SAFETY: both slices have at least `n` samples.
        unsafe { pw_gx_process(self.raw.as_ptr(), left.as_mut_ptr(), right.as_mut_ptr(), n) }
        // A filter pushed past its limit (Moog, at an end) must not reach the mix.
        if left.iter().chain(right.iter()).any(|x| !x.is_finite()) {
            left.fill(0.0);
            right.fill(0.0);
            self.clear();
        }
    }

    pub fn clear(&mut self) {
        // SAFETY: a live unit.
        unsafe { pw_gx_clear(self.raw.as_ptr()) }
    }
}

impl Drop for Unit {
    fn drop(&mut self) {
        // SAFETY: made by `pw_gx_new`, freed once.
        unsafe { pw_gx_free(self.raw.as_ptr()) }
    }
}

/// Guitarix's speaker cabinets (its impulse responses), at one sample rate.
pub struct Cabinet(NonNull<c_void>);

// SAFETY: as for `Unit`.
unsafe impl Send for Cabinet {}

impl Cabinet {
    pub fn new(rate: u32) -> Option<Cabinet> {
        // SAFETY: any rate in this range can be asked for.
        NonNull::new(unsafe { pw_cab_new(rate.clamp(8_000, 192_000)) }).map(Cabinet)
    }

    /// Plays the sound through cabinet `which` (see [`cabinet_names`]).
    pub fn process(&mut self, which: usize, left: &mut [f32], right: &mut [f32]) {
        let n = left.len().min(right.len()) as i32;
        let which = which.min(i32::MAX as usize) as i32;
        // SAFETY: both slices have at least `n` samples.
        unsafe {
            pw_cab_process(
                self.0.as_ptr(),
                which,
                left.as_mut_ptr(),
                right.as_mut_ptr(),
                n,
            )
        }
    }

    pub fn clear(&mut self) {
        // SAFETY: a live cabinet.
        unsafe { pw_cab_clear(self.0.as_ptr()) }
    }
}

impl Drop for Cabinet {
    fn drop(&mut self) {
        // SAFETY: made by `pw_cab_new`, freed once.
        unsafe { pw_cab_free(self.0.as_ptr()) }
    }
}

/// A Neural Amp Modeler capture (`.nam`), mono, resampled when it wants another rate.
pub struct NamModel(NonNull<c_void>);

// SAFETY: as for `Unit`.
unsafe impl Send for NamModel {}

impl NamModel {
    /// Reads the model for a project at `rate`. Allocates and reads the file.
    pub fn load(path: &Path, rate: u32) -> Result<NamModel, String> {
        let path = path
            .to_str()
            .and_then(|p| CString::new(p).ok())
            .ok_or("the file's name cannot be read")?;
        let mut error = [0 as c_char; 256];
        // SAFETY: a NUL-terminated path and a buffer of the length given.
        let raw = unsafe {
            pw_nam_load(
                path.as_ptr(),
                rate.clamp(8_000, 192_000),
                error.as_mut_ptr(),
                error.len() as i32,
            )
        };
        NonNull::new(raw)
            .map(NamModel)
            .ok_or_else(|| text(error.as_ptr()))
    }

    /// The delay of the rate conversion, in samples (0 when the rates agree).
    pub fn latency(&self) -> usize {
        // SAFETY: a live model.
        unsafe { pw_nam_latency(self.0.as_ptr()) }.max(0) as usize
    }

    /// The model's loudness in dB, if the file says.
    pub fn loudness(&self) -> Option<f32> {
        // SAFETY: a live model.
        let db = unsafe { pw_nam_loudness(self.0.as_ptr()) };
        (db < 999.0).then_some(db)
    }

    pub fn process(&mut self, samples: &mut [f32]) {
        let n = samples.len().min(i32::MAX as usize) as i32;
        // SAFETY: the slice has `n` samples.
        unsafe { pw_nam_process(self.0.as_ptr(), samples.as_mut_ptr(), n) }
    }
}

impl Drop for NamModel {
    fn drop(&mut self) {
        // SAFETY: made by `pw_nam_load`, freed once.
        unsafe { pw_nam_free(self.0.as_ptr()) }
    }
}
