//! The Drum Machine's kit as a track keeps it: the settings of its 48 pads, for a sample pad
//! the file it plays, and each pad's insert effects. Building the engine's drum machine from it
//! reads the sample files, so it runs on a background thread (see `engine_sync.rs`).

use prowave_engine::drum_machine::{
    default_kit, DrumMachine, PadKind, PadMeters, PadSettings, PADS,
};
use prowave_engine::sample_file::{read_sample, SampleData};

use crate::model::Insert;
use prowave_engine::FxKind;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

/// The longest sample a drum pad takes, in seconds (a drum hit, not a loop).
pub const MAX_PAD_SECONDS: f32 = 20.0;
/// The most insert effects on one pad's strip (as many as on a track's).
pub const MAX_PAD_INSERTS: usize = prowave_engine::MAX_INSERTS;

/// One pad: its settings, the sample file of a sample pad, and its strip's insert effects.
#[derive(Clone, Debug, PartialEq)]
pub struct PadUse {
    pub settings: PadSettings,
    pub sample: Option<PathBuf>,
    pub inserts: Vec<Insert>,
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
                sample: None,
                inserts: Vec::new(),
            }),
        }
    }

    /// The name a pad shows: the sample's file name for a sample pad, else its drum.
    pub fn pad_name(&self, pad: usize) -> String {
        match self.pads.get(pad) {
            Some(PadUse {
                settings,
                sample: Some(path),
                ..
            }) if settings.kind == PadKind::Sample => path.file_name().map_or_else(
                || PadKind::Sample.name().to_string(),
                |n| n.to_string_lossy().into_owned(),
            ),
            Some(p) => p.settings.kind.name().to_string(),
            None => String::new(),
        }
    }

    /// The name a pad shows, translated (a sample pad shows its file's name).
    pub fn pad_label(&self, pad: usize) -> String {
        match self.pads.get(pad) {
            Some(PadUse {
                settings,
                sample: Some(_),
                ..
            }) if settings.kind == PadKind::Sample => self.pad_name(pad),
            Some(p) => crate::i18n::tr(p.settings.kind.name()).to_string(),
            None => String::new(),
        }
    }

    /// The pads that play a sample, with their files: what has to be read before the kit can be
    /// swapped in. Two kits with the same list differ only in settings, which move live.
    pub fn sample_pads(&self) -> Vec<(usize, PathBuf)> {
        self.pads
            .iter()
            .enumerate()
            .filter(|(_, p)| p.settings.kind == PadKind::Sample)
            .filter_map(|(i, p)| p.sample.clone().map(|s| (i, s)))
            .collect()
    }

    /// Which effects sit on which pad, with what a running chain cannot change (the plug-in,
    /// the impulse response, a bank): two kits with the same list differ only in settings,
    /// which move live.
    pub fn insert_shape(&self) -> Vec<(usize, InsertShape)> {
        self.pads
            .iter()
            .enumerate()
            .flat_map(|(i, p)| {
                p.inserts.iter().take(MAX_PAD_INSERTS).map(move |x| {
                    // A Space Designer's response is made while the kit is built.
                    let reverb = x.kind == FxKind::Reverb;
                    let ir = x.ir_file.filter(|_| reverb);
                    let shape = (x.kind, x.plugin, x.hosted, ir, x.bank);
                    let ir_params = reverb.then(|| {
                        prowave_engine::IR_PARAMS
                            .map(|n| x.params[n].to_bits())
                            .to_vec()
                    });
                    (i, (shape, ir_params))
                })
            })
            .collect()
    }
}

/// What makes one pad insert a different running effect (see [`DrumsUse::insert_shape`]).
pub type InsertShape = (
    (
        FxKind,
        Option<crate::plugins::PluginId>,
        u32,
        Option<crate::ir_files::IrFileId>,
        Option<crate::fx_banks::BankId>,
    ),
    Option<Vec<u32>>,
);

/// The level meters of the pads of the Drum Machine on each track, filled by the engine.
fn meter_table() -> MutexGuard<'static, HashMap<usize, Arc<PadMeters>>> {
    static METERS: OnceLock<Mutex<HashMap<usize, Arc<PadMeters>>>> = OnceLock::new();
    METERS
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

/// The meters for the machine now going onto `track`.
pub fn set_meters(track: usize, meters: Arc<PadMeters>) {
    meter_table().insert(track, meters);
}

/// The meters of the machine on `track`, if one was built.
pub fn meters(track: usize) -> Option<Arc<PadMeters>> {
    meter_table().get(&track).cloned()
}

/// The engine's drum machine for `kit`: every sample pad's file is read (a pad whose file cannot
/// be read is silent, with the reason kept for [`error`]).
pub fn build_machine(kit: &DrumsUse, sample_rate: f32) -> DrumMachine {
    let mut samples: [Option<Arc<SampleData>>; PADS] = std::array::from_fn(|_| None);
    for (pad, path) in kit.sample_pads() {
        match crate::sampler_load::load_sample(&path, false) {
            Ok(s) if s.seconds() <= MAX_PAD_SECONDS => {
                set_error(&path, None);
                samples[pad] = Some(s);
            }
            Ok(_) => set_error(
                &path,
                Some(format!(
                    "{}: longer than {MAX_PAD_SECONDS} seconds",
                    path.display()
                )),
            ),
            Err(e) => {
                tracing::warn!("drum machine: {e}");
                set_error(&path, Some(e));
            }
        }
    }
    let settings = std::array::from_fn(|i| kit.pads[i].settings);
    let mut machine = DrumMachine::new(settings, samples, sample_rate);
    for (i, pad) in kit.pads.iter().enumerate() {
        if !pad.inserts.is_empty() {
            let n = pad.inserts.len().min(MAX_PAD_INSERTS);
            let inserts = &pad.inserts[..n];
            let mut chain = crate::engine_sync::chain_of(inserts, sample_rate);
            // A Space Designer with a response of its own: read and made here, as the thread
            // is not the audio one. (The tracks' are made by the IR jobs.)
            for (fx, insert) in chain.fx.iter_mut().zip(inserts) {
                let file = insert.ir_file.filter(|_| {
                    insert.kind == FxKind::Reverb
                        && insert.params[prowave_engine::sd::IR_TYPE].round() as i32 == 2
                });
                if let Some(id) = file {
                    let frames = crate::ir_files::resampled(id, sample_rate.round() as u32);
                    let conv = prowave_engine::Convolver::for_params_with(
                        &insert.params,
                        sample_rate,
                        frames.as_ref().map(|f| f.as_slice()),
                    );
                    drop(fx.set_convolver(Box::new(conv)));
                }
            }
            machine.set_chain(i, Some(chain));
        }
    }
    machine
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

/// Checks that `path` is a sample a pad can take (readable audio, not longer than
/// [`MAX_PAD_SECONDS`]) and returns why not. Reads the file: call it when the user picks one.
pub fn check_sample(path: &Path) -> Result<(), String> {
    let s = read_sample(path)?;
    if s.seconds() > MAX_PAD_SECONDS {
        return Err(format!(
            "{}: longer than {MAX_PAD_SECONDS} seconds",
            path.display()
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wav(frames: usize) -> Vec<u8> {
        let data = frames as u32 * 4;
        let mut v = b"RIFF".to_vec();
        v.extend_from_slice(&(36 + data).to_le_bytes());
        v.extend_from_slice(b"WAVEfmt ");
        v.extend_from_slice(&16u32.to_le_bytes());
        v.extend_from_slice(&3u16.to_le_bytes());
        v.extend_from_slice(&1u16.to_le_bytes());
        v.extend_from_slice(&48_000u32.to_le_bytes());
        v.extend_from_slice(&(48_000u32 * 4).to_le_bytes());
        v.extend_from_slice(&4u16.to_le_bytes());
        v.extend_from_slice(&32u16.to_le_bytes());
        v.extend_from_slice(b"data");
        v.extend_from_slice(&data.to_le_bytes());
        for i in 0..frames {
            v.extend_from_slice(&(if i < 300 { 0.7f32 } else { 0.2 }).to_le_bytes());
        }
        v
    }

    #[test]
    fn the_starting_kit_is_the_general_midi_layout_named_after_its_drums() {
        let kit = DrumsUse::new();
        assert_eq!(kit.pads.len(), 48);
        assert_eq!(kit.pad_name(0), "Kick");
        assert_eq!(kit.pad_name(6), "Closed Hi-Hat");
        assert_eq!(kit.pad_name(10), "Open Hi-Hat");
        assert_eq!(kit.pad_name(99), "");
        assert!(kit.sample_pads().is_empty());
        assert_eq!(DrumsUse::default(), kit);
    }

    #[test]
    fn a_sample_pad_is_named_after_its_file_and_listed_and_a_kit_with_it_builds_and_plays() {
        let dir = tempfile::tempdir().expect("temp dir");
        let file = dir.path().join("snap.wav");
        std::fs::write(&file, wav(9_600)).expect("write");
        let mut kit = DrumsUse::new();
        kit.pads[1].settings = PadKind::Sample.settings();
        kit.pads[1].sample = Some(file.clone());
        assert_eq!(kit.pad_name(1), "snap.wav");
        assert_eq!(kit.sample_pads(), vec![(1, file.clone())]);
        // A sample pad with no file keeps the name of its kind and is not listed.
        kit.pads[2].settings = PadKind::Sample.settings();
        assert_eq!(kit.pad_name(2), "Sample");
        assert_eq!(kit.sample_pads().len(), 1);
        let mut machine = build_machine(&kit, 48_000.0);
        machine.note_on(37, 127);
        let x: Vec<f32> = (0..4_800).map(|_| machine.render().0).collect();
        assert!(x.iter().any(|v| v.abs() > 0.1), "the sample pad sounds");
        machine.note_on(38, 127);
        assert_eq!(
            machine.active_voices(),
            1,
            "a sample pad with no file is silent"
        );
        assert!(error(&file).is_none());
        assert!(check_sample(&file).is_ok());
    }

    #[test]
    fn a_kit_is_built_again_only_for_what_a_running_chain_cannot_change() {
        let mut kit = DrumsUse::new();
        kit.pads[3].inserts = vec![Insert::new(FxKind::Gate), Insert::new(FxKind::Reverb)];
        let shape = kit.insert_shape();
        let mut moved = kit.clone();
        moved.pads[3].inserts[0].params[0] += 1.0;
        moved.pads[3].inserts[0].bypass = true;
        assert_eq!(moved.insert_shape(), shape, "a setting moves live");
        moved.pads[3].inserts[1].params[prowave_engine::IR_PARAMS[0]] += 1.0;
        assert_ne!(moved.insert_shape(), shape, "a new response");
        let mut swapped = kit.clone();
        swapped.pads[3].inserts[0] = Insert::new(FxKind::Delay);
        assert_ne!(swapped.insert_shape(), shape);
        // As many effects on a pad as on a track, and they all run.
        kit.pads[0].inserts = vec![Insert::new(FxKind::Gate); MAX_PAD_INSERTS + 3];
        assert_eq!(MAX_PAD_INSERTS, 15);
        assert_eq!(kit.insert_shape().len(), MAX_PAD_INSERTS + 2);
        let mut machine = build_machine(&kit, 48_000.0);
        machine.note_on(36, 127);
        assert!((0..4_800).any(|_| machine.render().0.abs() > 0.001));
    }

    #[test]
    fn a_missing_a_broken_or_a_too_long_sample_is_reported_and_the_pad_is_silent() {
        let dir = tempfile::tempdir().expect("temp dir");
        let gone = dir.path().join("gone.wav");
        let junk = dir.path().join("junk.wav");
        std::fs::write(&junk, b"nope").expect("write");
        let long = dir.path().join("long.wav");
        std::fs::write(&long, wav(48_000 * 25)).expect("write");
        let mut kit = DrumsUse::new();
        for (i, p) in [&gone, &junk, &long].into_iter().enumerate() {
            kit.pads[i].settings = PadKind::Sample.settings();
            kit.pads[i].sample = Some(p.clone());
        }
        let mut machine = build_machine(&kit, 48_000.0);
        for key in [36u8, 37, 38] {
            machine.note_on(key, 127);
        }
        assert_eq!(machine.active_voices(), 0);
        for p in [&gone, &junk, &long] {
            assert!(error(p).is_some(), "{}", p.display());
        }
        assert!(check_sample(&gone).is_err());
        assert!(check_sample(&long).unwrap_err().contains("longer"));
    }
}
