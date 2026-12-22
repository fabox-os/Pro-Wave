//! The Drum Machine's kit as a track keeps it: the settings of its 48 pads and, for a sample pad,
//! its Quick Sampler. A pad's channel strip is its own track (see `drum_tracks.rs`). Building the
//! engine's drum machine from a kit reads the sample files, so it runs on a background thread
//! (see `engine_sync/drums.rs`).

pub(crate) mod ops;
use prowave_engine::drum_machine::{
    default_kit, key_of, DrumMachine, PadKind, PadSampler, PadSettings, PADS,
};
use prowave_engine::sample_file::read_sample;
use prowave_engine::sampler::Sampler;

use crate::instruments::quick::{QuickDef, QuickMode};
use crate::model::SamplerUse;
use crate::sampler_load::{SamplerSource, MAX_TOTAL_FRAMES};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, OnceLock};

/// One pad: its settings and, for a sample pad, its Quick Sampler.
#[derive(Clone, Debug, PartialEq)]
pub struct PadUse {
    pub settings: PadSettings,
    pub sampler: Option<Box<SamplerUse>>,
}

impl PadUse {
    /// The Quick Sampler of a sample pad.
    pub fn quick(&self) -> Option<&QuickDef> {
        match &self.sampler.as_ref()?.source {
            SamplerSource::Quick(q) if self.settings.kind == PadKind::Sample => Some(q),
            _ => None,
        }
    }

    /// The sound file of a sample pad.
    pub fn sample(&self) -> Option<&Path> {
        let path = self.quick()?.path.as_path();
        (!path.as_os_str().is_empty()).then_some(path)
    }

    /// Gives the pad (number `pad`) the sound at `path`, whole: the pad becomes a sample pad.
    /// A sample pad keeps how its Quick Sampler plays; the trim, loop and slices start again.
    pub fn set_sound(&mut self, pad: usize, path: &Path) {
        if self.settings.kind != PadKind::Sample {
            self.settings = PadKind::Sample.settings();
            self.sampler = None;
        }
        let sampler = self
            .sampler
            .get_or_insert_with(|| Box::new(pad_sampler(pad, PathBuf::new())));
        if let SamplerSource::Quick(q) = &mut sampler.source {
            q.path = path.to_path_buf();
            (q.start, q.end, q.loop_start, q.loop_end) = (0, 0, 0, 0);
            q.slices.clear();
            q.reverse = false;
            q.root = key_of(pad);
        }
        sampler.edit = None;
    }
}

/// The Quick Sampler a sample pad starts with: the sound once through, at its own pitch on the
/// pad's key, the first slice there too.
pub fn pad_sampler(pad: usize, path: PathBuf) -> SamplerUse {
    let mut q = QuickDef::new(path);
    q.mode = QuickMode::OneShot;
    (q.root, q.slice_key) = (key_of(pad), key_of(pad));
    SamplerUse::new(SamplerSource::Quick(Box::new(q)))
}

/// The key pad `pad` plays its Quick Sampler at: its own, or the first slice's.
fn played_key(pad: usize, sampler: &SamplerUse) -> u8 {
    match &sampler.source {
        SamplerSource::Quick(q) if q.mode == QuickMode::Slice => q.slice_key.min(127),
        _ => key_of(pad),
    }
}

/// A track's Drum Machine: 48 pads on the keys 36 to 83.
#[derive(Clone, Debug, PartialEq)]
pub struct DrumsUse {
    pub pads: [PadUse; PADS],
}

impl Default for DrumsUse {
    fn default() -> Self {
        Self::new()
    }
}

impl DrumsUse {
    /// The starting kit: the General MIDI layout of synthesized drums.
    pub fn new() -> Self {
        let kit = default_kit();
        Self {
            pads: std::array::from_fn(|i| PadUse {
                settings: kit[i],
                sampler: None,
            }),
        }
    }

    /// The name a pad shows: the sample's file name for a sample pad, else its drum.
    pub fn pad_name(&self, pad: usize) -> String {
        let Some(p) = self.pads.get(pad) else {
            return String::new();
        };
        match p.sample().and_then(Path::file_name) {
            Some(n) => n.to_string_lossy().into_owned(),
            None => p.settings.kind.name().to_string(),
        }
    }

    /// The name a pad shows, translated (a sample pad shows its file's name).
    pub fn pad_label(&self, pad: usize) -> String {
        match self.pads.get(pad) {
            Some(p) if p.sample().is_some() => self.pad_name(pad),
            Some(p) => crate::i18n::tr(p.settings.kind.name()).to_string(),
            None => String::new(),
        }
    }

    /// The sample pads with their files.
    pub fn sample_pads(&self) -> Vec<(usize, PathBuf)> {
        self.pads
            .iter()
            .enumerate()
            .filter_map(|(i, p)| p.sample().map(|s| (i, s.to_path_buf())))
            .collect()
    }

    /// Whether `other` needs the same engine machine: the same kinds of pads, and Quick Samplers
    /// that play the same parts of the same sounds. Everything else moves while it plays.
    pub fn same_machine(&self, other: &DrumsUse) -> bool {
        self.pads.iter().zip(&other.pads).all(|(a, b)| {
            let part = |p: &PadUse| p.sampler.as_ref().map(|s| (&s.source, &s.edit)).is_some();
            a.settings.kind == b.settings.kind
                && part(a) == part(b)
                && match (&a.sampler, &b.sampler) {
                    (Some(a), Some(b)) => a.source == b.source && a.edit == b.edit,
                    _ => true,
                }
        })
    }
}

/// The engine's drum machine for `kit`: every sample pad's file is read (a pad whose file cannot
/// be read is silent, with the reason kept for [`error`]). The pads together may hold
/// [`MAX_TOTAL_FRAMES`] of sound.
pub fn build_machine(kit: &DrumsUse, sample_rate: f32) -> DrumMachine {
    let mut samplers: [Option<PadSampler>; PADS] = std::array::from_fn(|_| None);
    let mut counted = HashSet::new();
    let mut frames = 0usize;
    for (i, pad) in kit.pads.iter().enumerate() {
        let (Some(used), Some(path)) = (&pad.sampler, pad.sample()) else {
            continue;
        };
        set_error(path, None);
        let zones = match crate::sampler_load::build_edited(&used.source, used.edit.as_deref()) {
            Ok(zones) => zones,
            Err(e) => {
                tracing::warn!("drum machine: {e}");
                set_error(path, Some(e));
                continue;
            }
        };
        for z in &zones {
            if counted.insert(std::sync::Arc::as_ptr(&z.sample)) {
                frames = frames.saturating_add(z.sample.frames.len());
            }
        }
        if frames > MAX_TOTAL_FRAMES {
            set_error(path, Some(format!("{}: too much sound", path.display())));
            continue;
        }
        let mut sampler = Sampler::new(zones, sample_rate, used.params);
        sampler.set_settings(used.settings);
        samplers[i] = Some(PadSampler {
            sampler: Box::new(sampler),
            key: played_key(i, used),
        });
    }
    let settings = std::array::from_fn(|i| kit.pads[i].settings);
    DrumMachine::new(settings, samplers, sample_rate)
}

// ---------------------------------------------------------------------------------------------
// What went wrong, for the window.

fn errors() -> MutexGuard<'static, HashMap<PathBuf, String>> {
    static ERRORS: OnceLock<Mutex<HashMap<PathBuf, String>>> = OnceLock::new();
    ERRORS
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

fn set_error(path: &Path, error: Option<String>) {
    let mut map = errors();
    match error {
        Some(e) => {
            map.insert(path.to_path_buf(), e);
        }
        None => {
            map.remove(path);
        }
    }
}

/// Why the sample at `path` could not be used the last time a kit was built.
pub fn error(path: &Path) -> Option<String> {
    errors().get(path).cloned()
}

/// Checks that `path` is a sound a pad can take and returns why not. Reads the file: call it
/// when the user picks one.
pub fn check_sample(path: &Path) -> Result<(), String> {
    read_sample(path).map(|_| ())
}

#[cfg(test)]
mod tests;
