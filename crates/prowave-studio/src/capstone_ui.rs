//! Capstone (Mix > Capstone…): a song mastered so its loudness, frequency balance, peak level
//! and stereo width follow a reference track (Logic: the Mastering Assistant's idea of starting
//! from a sound you like). The work is `prowave_engine::capstone`, run on a background thread
//! with progress and Cancel.
//!
//! The window takes a target and a reference (audio files), the finish (limiter or not, the
//! ceiling, the file's depth), and shows what the match did: the loudness of the target, the
//! reference and the result, the true peak of the result, and the matching EQ it made (mid and
//! side). The result is written to a WAV file, or written and put on a new track.
//!
//! Not here yet: hearing the original and the result against each other at equal loudness,
//! and mastering the selected region or the whole project without a file first.
use crate::file_dialog::{FileDialogSpec, Picker};
use crate::i18n::{tr, trf};
use crate::model::Project;
use crate::waker::Waker;
use prowave_engine::capstone::{
    self as cap, lufs_reading as lufs, Ceiling, Config, Depth, Finish, Input, MatchError, Matched,
    Stereo,
};
use prowave_engine::AudioFile;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU8, Ordering};
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::sync::Arc;

/// The ceilings offered: the sample peak at the original's -0.016 dBFS, then true-peak ones.
pub const CEILINGS: [Option<f64>; 5] = [None, Some(-0.1), Some(-0.3), Some(-0.5), Some(-1.0)];

/// The finish and the file, as the window is set.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    pub limiter: bool,
    pub normalize: bool,
    /// Index into [`CEILINGS`].
    pub ceiling: usize,
    /// Index into [`DEPTHS`].
    pub depth: usize,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            limiter: true,
            normalize: true,
            ceiling: 0,
            depth: 1,
        }
    }
}

impl Settings {
    pub fn finish(&self) -> Finish {
        Finish {
            limiter: self.limiter,
            normalize: self.normalize,
            ceiling: match CEILINGS[self.ceiling.min(CEILINGS.len() - 1)] {
                None => Ceiling::SamplePeak,
                Some(db) => Ceiling::TruePeak(db),
            },
        }
    }
}

/// Where a running job is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Stage {
    Reading = 0,
    Matching = 1,
    Finishing = 2,
}

/// A match (or only its finish) running on its thread.
pub struct Job {
    pub progress: Arc<AtomicU32>,
    pub stage: Arc<AtomicU8>,
    pub cancel: Arc<AtomicBool>,
    pub rx: Receiver<Result<Outcome, String>>,
}

impl Job {
    pub fn fraction(&self) -> f32 {
        f32::from_bits(self.progress.load(Ordering::Relaxed))
    }

    pub fn stage(&self) -> Stage {
        match self.stage.load(Ordering::Relaxed) {
            0 => Stage::Reading,
            1 => Stage::Matching,
            _ => Stage::Finishing,
        }
    }
}

pub enum Outcome {
    /// A whole match.
    Matched(Box<Done>),
    /// A new finish of the match there is.
    Finished(Finished),
}

/// A finished result and what is measured on it.
pub struct Finished {
    pub result: Arc<Stereo>,
    pub lufs: Option<f64>,
    pub true_peak_db: f64,
}

/// A match that is done.
pub struct Done {
    pub matched: Arc<Matched>,
    pub target_lufs: Option<f64>,
    pub reference_lufs: Option<f64>,
    pub finished: Finished,
    /// The target file's name, for the result's.
    pub stem: String,
}

/// A file panel to open on the next frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pick {
    Target,
    Reference,
    Save { add: bool },
}

/// A file being written, and whether it then goes on a new track.
pub struct Saving {
    pub path: PathBuf,
    pub rx: Receiver<Result<(), String>>,
    pub add: bool,
}

/// The window's state.
#[derive(Default)]
pub struct Capstone {
    pub open: bool,
    pub target: Option<PathBuf>,
    pub reference: Option<PathBuf>,
    pub settings: Settings,
    pub pick: Option<Pick>,
    pub job: Option<Job>,
    pub done: Option<Done>,
    /// The last failure, shown until the next match.
    pub error: Option<String>,
    pub saving: Option<Saving>,
    /// What the last save did.
    pub note: Option<String>,
}

impl Capstone {
    pub fn busy(&self) -> bool {
        self.job.is_some() || self.saving.is_some()
    }
}

/// Opens or closes the window (the menu entry).
pub fn toggle(s: &mut crate::ViewState) {
    s.capstone.open = !s.capstone.open;
}

pub const DEPTHS: [Depth; 3] = [Depth::Pcm16, Depth::Pcm24, Depth::Float32];
/// The curve is drawn from 20 Hz to 20 kHz, from -18 to +18 dB.
pub const CURVE_DB: f64 = 18.0;

/// The words for what stopped a match.
fn error_words(e: &MatchError) -> String {
    match e {
        MatchError::TargetTooLong => tr("The target is longer than 15 minutes").into(),
        MatchError::TargetTooShort => tr("The target is too short").into(),
        MatchError::ReferenceTooLong => tr("The reference is longer than 15 minutes").into(),
        MatchError::ReferenceTooShort => tr("The reference is too short").into(),
        MatchError::TargetChannels => tr("The target has more than two channels").into(),
        MatchError::ReferenceChannels => tr("The reference has more than two channels").into(),
        MatchError::TargetEqualsReference => tr("The target and the reference are the same").into(),
        MatchError::Cancelled => "cancelled".into(),
    }
}

pub fn file_name(p: &Path) -> String {
    p.file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Reads `path`: its channels (one or two; more are refused with an empty error), at its rate,
/// at most a little over 15 minutes (a longer file is then refused by the checks).
fn read(path: &Path, progress: &mut dyn FnMut(f32) -> bool) -> Result<Input, String> {
    let file =
        AudioFile::open(path).map_err(|e| trf("Cannot read {}: {}", &[&file_name(path), &e]))?;
    if file.channels > 2 {
        return Err(String::new());
    }
    let max = Config::default().max_length + 1.0;
    let st = file
        .read_stereo_up_to(max, |p, _| progress(p))
        .map_err(|e| trf("Cannot read {}: {}", &[&file_name(path), &e]))?
        .ok_or_else(|| "cancelled".to_string())?;
    let mut l = Vec::with_capacity(st.len() / 2);
    let mut r = Vec::with_capacity(st.len() / 2);
    for [a, b] in st.as_chunks::<2>().0 {
        l.push(f64::from(*a));
        r.push(f64::from(*b));
    }
    drop(st);
    let channels = if file.channels == 1 {
        vec![l]
    } else {
        vec![l, r]
    };
    Ok(Input {
        channels,
        rate: file.sample_rate,
    })
}

fn measure(s: &Stereo, rate: u32) -> Option<f64> {
    lufs::integrated_lufs(&[&s.l, &s.r], rate)
}

/// Finishes `m` and measures the result.
fn finish_and_measure(
    m: &Matched,
    how: Finish,
    cfg: &Config,
    progress: &mut dyn FnMut(f32) -> bool,
) -> Result<Finished, String> {
    let result =
        cap::finish(m, &how, cfg, &mut |x| progress(x * 0.8)).map_err(|e| error_words(&e))?;
    let rate = cfg.internal_sample_rate;
    let lufs_result = measure(&result, rate);
    let true_peak_db = lufs::db(lufs::true_peak(&[&result.l, &result.r]));
    if !progress(1.0) {
        return Err("cancelled".into());
    }
    Ok(Finished {
        result: Arc::new(result),
        lufs: lufs_result,
        true_peak_db,
    })
}

pub fn spawn_job(
    name: &str,
    run: impl FnOnce(&dyn Fn(f32) -> bool, &AtomicU8) -> Result<Outcome, String> + Send + 'static,
    stage: Stage,
) -> Result<Job, String> {
    let progress = Arc::new(AtomicU32::new(0));
    let stage = Arc::new(AtomicU8::new(stage as u8));
    let cancel = Arc::new(AtomicBool::new(false));
    let (tx, rx) = channel();
    let (p, st, c) = (progress.clone(), stage.clone(), cancel.clone());
    std::thread::Builder::new()
        .name(name.into())
        .spawn(move || {
            let set = |x: f32| {
                p.store(x.to_bits(), Ordering::Relaxed);
                !c.load(Ordering::Relaxed)
            };
            let _ = tx.send(run(&set, &st));
        })
        .map_err(|e| e.to_string())?;
    Ok(Job {
        progress,
        stage,
        cancel,
        rx,
    })
}

/// Starts matching `target` to `reference`.
pub fn start_match(c: &mut Capstone, target: PathBuf, reference: PathBuf) {
    let how = c.settings.finish();
    let stem = target
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let run = move |set: &dyn Fn(f32) -> bool, stage: &AtomicU8| -> Result<Outcome, String> {
        let cfg = Config::default();
        let words = |e: String, which: MatchError| {
            if e.is_empty() {
                error_words(&which)
            } else {
                e
            }
        };
        let t_in = read(&target, &mut |x| set(0.1 * x))
            .map_err(|e| words(e, MatchError::TargetChannels))?;
        let r_in = read(&reference, &mut |x| set(0.1 + 0.1 * x))
            .map_err(|e| words(e, MatchError::ReferenceChannels))?;
        stage.store(Stage::Matching as u8, Ordering::Relaxed);
        let (t, r, _) = cap::prepare(t_in, r_in, &cfg).map_err(|e| error_words(&e))?;
        if !set(0.25) {
            return Err("cancelled".into());
        }
        let rate = cfg.internal_sample_rate;
        let target_lufs = measure(&t, rate);
        let reference_lufs = measure(&r, rate);
        let matched = cap::match_to(&t, &r, &cfg, &mut |x| set(0.25 + 0.55 * x))
            .map_err(|e| error_words(&e))?;
        drop(r);
        stage.store(Stage::Finishing as u8, Ordering::Relaxed);
        let finished = finish_and_measure(&matched, how, &cfg, &mut |x| set(0.8 + 0.2 * x))?;
        Ok(Outcome::Matched(Box::new(Done {
            matched: Arc::new(matched),
            target_lufs,
            reference_lufs,
            finished,
            stem,
        })))
    };
    match spawn_job("prowave-capstone", run, Stage::Reading) {
        Ok(job) => {
            c.job = Some(job);
            c.error = None;
            c.note = None;
        }
        Err(e) => c.error = Some(e),
    }
}

/// Finishes the match there is again with the window's settings.
pub fn start_finish(c: &mut Capstone) {
    let Some(done) = c.done.as_ref() else {
        return;
    };
    let how = c.settings.finish();
    let matched = done.matched.clone();
    let run = move |set: &dyn Fn(f32) -> bool, _: &AtomicU8| {
        finish_and_measure(&matched, how, &Config::default(), &mut |x| set(x))
            .map(Outcome::Finished)
    };
    if let Ok(job) = spawn_job("prowave-capstone-finish", run, Stage::Finishing) {
        c.job = Some(job);
    }
}

/// Writes the result to `path` on a thread; `add`: then put it on a new track.
pub fn start_save(c: &mut Capstone, path: PathBuf, add: bool) {
    let Some(done) = c.done.as_ref() else {
        return;
    };
    let result = done.finished.result.clone();
    let depth = DEPTHS[c.settings.depth.min(DEPTHS.len() - 1)];
    let rate = Config::default().internal_sample_rate;
    let (tx, rx) = channel();
    let to = path.clone();
    let spawned = std::thread::Builder::new()
        .name("prowave-capstone-save".into())
        .spawn(move || {
            let _ = tx.send(cap::write_wav(&to, &result, rate, depth).map_err(|e| e.to_string()));
        });
    if spawned.is_ok() {
        c.saving = Some(Saving { path, rx, add });
    }
}

/// Takes in what the threads have finished. Call once a frame, with the project (a saved
/// result may go on a new track). Returns whether a thread is still at work.
pub fn poll(c: &mut Capstone, p: &mut Project, waker: &Waker) -> bool {
    let mut running = false;
    if let Some(job) = &c.job {
        match job.rx.try_recv() {
            Ok(Ok(Outcome::Matched(done))) => {
                c.done = Some(*done);
                c.job = None;
            }
            Ok(Ok(Outcome::Finished(f))) => {
                if let Some(done) = c.done.as_mut() {
                    done.finished = f;
                }
                c.job = None;
            }
            Ok(Err(e)) => {
                if e != "cancelled" {
                    c.error = Some(e);
                }
                c.job = None;
            }
            Err(TryRecvError::Empty) => running = true,
            Err(TryRecvError::Disconnected) => c.job = None,
        }
    }
    if let Some(saving) = &c.saving {
        match saving.rx.try_recv() {
            Ok(result) => {
                let (path, add) = (saving.path.clone(), saving.add);
                c.saving = None;
                c.note = Some(match result {
                    Err(e) => trf("Cannot write {}: {}", &[&file_name(&path), &e]),
                    Ok(()) if add => match crate::import::import_audio(p, &path, waker) {
                        Ok(()) => trf("Added {} as a new track", &[&file_name(&path)]),
                        Err(e) => trf("Cannot read {}: {}", &[&file_name(&path), &e]),
                    },
                    Ok(()) => trf("Saved {}", &[&file_name(&path)]),
                });
            }
            Err(TryRecvError::Empty) => running = true,
            Err(TryRecvError::Disconnected) => c.saving = None,
        }
    }
    running
}

/// The audio files the two Choose… buttons offer.
pub const AUDIO: [&str; 8] = ["wav", "aif", "aiff", "flac", "mp3", "ogg", "m4a", "caf"];

/// The name a saved result is offered under.
pub fn suggested_name(c: &Capstone) -> String {
    let stem = c
        .done
        .as_ref()
        .map(|d| format!("{} {}", d.stem, tr("Capstone")))
        .unwrap_or_default();
    format!("{}.wav", stem.trim())
}

/// The file dialog behind `pick`.
pub fn dialog(c: &Capstone, pick: Pick) -> FileDialogSpec {
    let audio = |title: &str| {
        FileDialogSpec::new(Picker::OpenFile)
            .title(title)
            .filter(tr("Audio Files"), &AUDIO)
    };
    match pick {
        Pick::Target => audio(tr("Choose the target")),
        Pick::Reference => audio(tr("Choose the reference")),
        Pick::Save { .. } => FileDialogSpec::new(Picker::SaveFile)
            .filter("WAV", &["wav"])
            .name(suggested_name(c)),
    }
}

/// Does what `pick` was for with the path chosen.
pub fn picked(c: &mut Capstone, pick: Pick, path: PathBuf) {
    match pick {
        Pick::Target => c.target = Some(path),
        Pick::Reference => c.reference = Some(path),
        Pick::Save { add } => start_save(c, path.with_extension("wav"), add),
    }
}

/// After the window changed the finish: a new finish of the match there is, no new match
/// needed.
pub fn refinish(c: &mut Capstone, before: Settings) {
    let changed = (before.limiter, before.normalize, before.ceiling)
        != (c.settings.limiter, c.settings.normalize, c.settings.ceiling);
    if changed && c.done.is_some() && !c.busy() {
        start_finish(c);
    }
}

/// The name of a ceiling in the list.
pub fn ceiling_name(ceiling: Option<f64>) -> String {
    match ceiling {
        None => tr("Sample peak (-0.016 dBFS)").to_string(),
        Some(db) => format!("{db:.1} dBTP"),
    }
}

/// The name of a file depth.
pub fn depth_name(depth: usize) -> &'static str {
    match DEPTHS[depth.min(DEPTHS.len() - 1)] {
        Depth::Pcm16 => tr("16-bit"),
        Depth::Pcm24 => tr("24-bit"),
        Depth::Float32 => tr("32-bit float"),
    }
}

/// What a running job is doing.
pub fn stage_name(stage: Stage) -> &'static str {
    match stage {
        Stage::Reading => tr("Reading"),
        Stage::Matching => tr("Matching"),
        Stage::Finishing => tr("Finishing"),
    }
}

/// The readings of a match that is done, as name and value.
pub fn readings(done: &Done) -> [(&'static str, String); 4] {
    [
        (tr("Target loudness"), db_text(done.target_lufs, "LUFS")),
        (
            tr("Reference loudness"),
            db_text(done.reference_lufs, "LUFS"),
        ),
        (tr("Result loudness"), db_text(done.finished.lufs, "LUFS")),
        (
            tr("Result true peak"),
            db_text(Some(done.finished.true_peak_db), "dBTP"),
        ),
    ]
}

/// The points of an EQ curve of the match: how far along the logarithmic axis from 20 Hz to
/// 20 kHz (0 to 1), and the gain in dB.
pub fn eq_points(smoothed: &[f64]) -> Vec<(f32, f64)> {
    let rate = f64::from(Config::default().internal_sample_rate);
    let n = Config::default().fft_size as f64;
    let along = |hz: f64| {
        let t = (hz.ln() - 20f64.ln()) / (20_000f64.ln() - 20f64.ln());
        t.clamp(0.0, 1.0) as f32
    };
    smoothed
        .iter()
        .enumerate()
        .skip(1)
        .filter_map(|(i, g)| {
            let hz = i as f64 * rate / n;
            (20.0..=20_000.0)
                .contains(&hz)
                .then(|| (along(hz), 20.0 * g.max(1e-9).log10()))
        })
        .collect()
}

pub fn db_text(v: Option<f64>, unit: &str) -> String {
    match v {
        Some(v) if v.is_finite() => format!("{v:.1} {unit}"),
        _ => "–".to_string(),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests;
