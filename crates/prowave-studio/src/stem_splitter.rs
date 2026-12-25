//! Mix > Stem Splitter… (Logic Pro: Functions > Stem Splitter): splits the selected audio region
//! into Vocals, Drums, Bass and Other on new tracks of one folder stack, and mutes the region.
//! The separation is classic signal processing, not a trained model (`prowave_engine::stems`
//! says what that means); the window says so too. It runs on a worker thread.
use crate::i18n::{tr, trf};
use crate::menu_features::Feature;
use crate::menu_features::WindowId;
pub use crate::model::Project;
use crate::model::{Region, Track, TrackKind};
use crate::waker::Waker;
use crate::ViewState;
use prowave_engine::stems::{split, Stem};
use prowave_engine::{write_wav, AudioFile};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;

pub const FEATURE: Feature = Feature {
    labels: LABELS,
    enabled,
    apply,
    window: Some(WindowId::StemSplitter),
    ..Feature::NONE
};

const LABELS: &[&str] = &["Stem Splitter…"];

/// The Stem Splitter window.
pub struct StemSplitter {
    pub target: Option<Source>,
    /// Which stems to keep, in the order of [`Stem::ALL`].
    pub keep: [bool; 4],
    pub job: Option<Job>,
    pub error: Option<String>,
}

impl Default for StemSplitter {
    fn default() -> Self {
        Self {
            target: None,
            keep: [true; 4],
            job: None,
            error: None,
        }
    }
}

impl StemSplitter {
    pub fn is_open(&self) -> bool {
        self.target.is_some()
    }
}

/// The region being split, as it was when the window opened.
#[derive(Clone)]
pub struct Source {
    pub track: usize,
    pub region: usize,
    pub name: String,
    /// The audio file and the part of it the region plays.
    pub path: PathBuf,
    pub start_frame: u64,
    pub len_frames: Option<u64>,
    pub start_bar: f32,
    pub len_bars: f32,
    pub params: crate::model::RegionParams,
}

/// The stem files written, or `None` when the job was cancelled.
pub type Split = Result<Option<Vec<(Stem, PathBuf)>>, String>;

pub struct Job {
    pub handle: JoinHandle<Split>,
    pub cancel: Arc<AtomicBool>,
    /// Thousandths done.
    pub done: Arc<AtomicU32>,
}

impl Drop for Job {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Release);
    }
}

/// The selected audio region.
fn selected(p: &Project, s: &ViewState) -> Option<Source> {
    let (t, r) = s.tracks.selected?;
    let region = p.tracks.get(t)?.regions.get(r)?;
    let audio = region.audio.as_ref()?;
    Some(Source {
        track: t,
        region: r,
        name: region.name.clone(),
        path: audio.file.path.clone(),
        start_frame: audio.start_frame,
        len_frames: audio.len_frames,
        start_bar: region.start_bar,
        len_bars: region.len_bars,
        params: region.params,
    })
}

pub fn enabled(_label: &str, p: &Project, s: &ViewState) -> bool {
    selected(p, s).is_some()
}

pub fn apply(_label: &str, p: &mut Project, s: &mut ViewState) {
    s.stems.job = None;
    s.stems.error = None;
    s.stems.target = selected(p, s);
}

/// The name of a stem, as its checkbox and its track show it.
pub fn stem_name(stem: Stem) -> &'static str {
    match stem {
        Stem::Vocals => tr("Vocals"),
        Stem::Drums => tr("Drums"),
        Stem::Bass => tr("Bass"),
        Stem::Other => tr("Other"),
    }
}

/// The name of a stem's file: the region's name without the characters a path cannot hold.
fn file_stem(region: &str, stem: Stem) -> String {
    let clean: String = region
        .chars()
        .filter(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_'))
        .take(60)
        .collect();
    let clean = clean.trim();
    let clean = if clean.is_empty() { "Stem" } else { clean };
    // The file names stay in English, whatever the language.
    let part = match stem {
        Stem::Vocals => "Vocals",
        Stem::Drums => "Drums",
        Stem::Bass => "Bass",
        Stem::Other => "Other",
    };
    format!("{clean} - {part}")
}

/// Reads the source's part of its file, splits it and writes the kept stems into `dir`.
fn render(
    source: &Source,
    keep: [bool; 4],
    dir: &Path,
    cancel: &AtomicBool,
    done: &AtomicU32,
) -> Split {
    let report = |x: f32| {
        done.store((x * 1000.0) as u32, Ordering::Relaxed);
        !cancel.load(Ordering::Acquire)
    };
    let file = AudioFile::open(&source.path).map_err(|e| e.to_string())?;
    let samples = file.read_stereo().map_err(|e| e.to_string())?;
    let start = usize::try_from(source.start_frame)
        .unwrap_or(usize::MAX)
        .saturating_mul(2)
        .min(samples.len());
    let end = source.len_frames.map_or(samples.len(), |len| {
        let len = usize::try_from(len).unwrap_or(usize::MAX);
        start
            .saturating_add(len.saturating_mul(2))
            .min(samples.len())
    });
    // `read_stereo` stops after ten minutes: never split a part that was cut short.
    let wanted = source
        .len_frames
        .map_or(file.frames, |len| source.start_frame.saturating_add(len));
    if wanted > (samples.len() / 2) as u64 + u64::from(file.sample_rate) {
        return Err(tr("Only the first ten minutes of a file can be split").to_string());
    }
    let part = &samples[start..end];
    if part.is_empty() {
        return Err(tr("The region has no sound to split").to_string());
    }
    let Some(stems) = split(part, file.sample_rate, |x| report(0.9 * x)) else {
        return Ok(None);
    };
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let mut files = Vec::new();
    for ((stem, samples), keep) in Stem::ALL.into_iter().zip(&stems).zip(keep) {
        if !keep {
            continue;
        }
        if cancel.load(Ordering::Acquire) {
            return Ok(None);
        }
        let path = crate::bounce::free_path(dir, &file_stem(&source.name, stem));
        write_wav(&path, samples, file.sample_rate)
            .map_err(|e| format!("{}: {e}", path.display()))?;
        files.push((stem, path));
    }
    report(1.0);
    Ok(Some(files))
}

/// Splits on a thread.
pub fn start(source: Source, keep: [bool; 4], dir: PathBuf) -> Result<Job, String> {
    let cancel = Arc::new(AtomicBool::new(false));
    let done = Arc::new(AtomicU32::new(0));
    let handle = {
        let (cancel, done) = (cancel.clone(), done.clone());
        std::thread::Builder::new()
            .name("prowave-stem-splitter".into())
            .spawn(move || render(&source, keep, &dir, &cancel, &done))
            .map_err(|e| e.to_string())?
    };
    Ok(Job {
        handle,
        cancel,
        done,
    })
}

/// Where the source region is now: at its old place, or wherever it moved to.
fn find_region(p: &Project, source: &Source) -> Option<(usize, usize)> {
    let is_it = |r: &Region| {
        r.audio
            .as_ref()
            .is_some_and(|a| a.file.path == source.path && a.start_frame == source.start_frame)
    };
    let there = p
        .tracks
        .get(source.track)
        .and_then(|t| t.regions.get(source.region));
    if there.is_some_and(is_it) {
        return Some((source.track, source.region));
    }
    p.tracks
        .iter()
        .enumerate()
        .find_map(|(t, track)| Some((t, track.regions.iter().position(is_it)?)))
}

/// Adds a track for each stem, gathers them into a folder stack and mutes the source region.
pub fn place(
    p: &mut Project,
    source: &Source,
    files: &[(Stem, PathBuf)],
    waker: &Waker,
) -> Result<(), String> {
    let mut regions = Vec::new();
    for (stem, path) in files {
        let file = AudioFile::open(path).map_err(|e| e.to_string())?;
        let name = format!("{} - {}", source.name, stem_name(*stem));
        let mut params = source.params;
        params.mute = false;
        regions.push((
            stem_name(*stem),
            Region {
                name,
                start_bar: source.start_bar,
                len_bars: source.len_bars,
                notes: Vec::new(),
                controls: Vec::new(),
                folder: None,
                generated: None,
                aria: None,
                audio: Some(crate::import::audio_region(file, waker)),
                params,
                ..Default::default()
            },
        ));
    }
    let Some((track, index)) = find_region(p, source) else {
        return Err(tr("The region that was split is not there any more").to_string());
    };
    p.tracks[track].regions[index].params.mute = true;
    let (volume_db, pan, output) = {
        let from = &p.tracks[track];
        (from.volume_db, from.pan, from.output)
    };
    let first = p.tracks.len();
    for (name, region) in regions {
        // The same fader, pan and output as the source: together the stems sound like it did.
        let mut stem = Track::new(name, TrackKind::Audio);
        (stem.volume_db, stem.pan, stem.output) = (volume_db, pan, output);
        stem.regions.push(region);
        p.tracks.push(stem);
    }
    let added: Vec<usize> = (first..p.tracks.len()).collect();
    if let Some(folder) = p.create_track_stack(&added, false) {
        p.tracks[folder].name = trf("{} stems", &[&source.name]);
    }
    p.song_rev += 1;
    Ok(())
}

/// Takes the files of a finished job into the project. Returns whether they were added.
pub fn collect(p: &mut Project, s: &mut ViewState, waker: &Waker) -> bool {
    let window = &mut s.stems;
    if !window.job.as_ref().is_some_and(|j| j.handle.is_finished()) {
        return false;
    }
    let Some(mut job) = window.job.take() else {
        return false;
    };
    let handle = std::mem::replace(&mut job.handle, std::thread::spawn(|| Ok(None)));
    let result = match handle.join() {
        Ok(result) => result,
        Err(_) => Err(tr("the stem split stopped unexpectedly").to_string()),
    };
    let (Some(source), Ok(Some(files))) = (&window.target, &result) else {
        window.error = result.err();
        return false;
    };
    match place(p, source, files, waker) {
        Ok(()) => window.target = None,
        Err(e) => window.error = Some(e),
    }
    window.target.is_none()
}

/// The Split button.
pub fn split_chosen(w: &mut StemSplitter) {
    let Some(source) = w.target.clone() else {
        return;
    };
    match start(source, w.keep, crate::project_io::bounces_dir()) {
        Ok(job) => {
            w.job = Some(job);
            w.error = None;
        }
        Err(e) => w.error = Some(e),
    }
}

/// The window closed: a split under way is stopped.
pub fn close(w: &mut StemSplitter) {
    w.job = None;
    w.target = None;
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests;
