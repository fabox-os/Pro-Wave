//! Putting a loop in a cell: from the selected region, or from an audio file (matched to the
//! project's tempo and key on a thread, as the Loop Browser does).
use std::path::PathBuf;
use std::sync::mpsc::Receiver;

use super::set_cell;
use super::LiveCell;
use super::Mode;
use crate::file_dialog::FileDialogSpec;
use crate::file_dialog::Picker;
use crate::i18n::tr;
use crate::i18n::trf;
pub use crate::model::Project;
use crate::model::Region;
pub use crate::model::TrackKind;
use crate::waker::Waker;
use crate::ViewState;
use std::path::Path;
use std::sync::mpsc;
use std::sync::mpsc::TryRecvError;
/// An audio file being made ready for a cell.
pub struct CellJob {
    pub track: usize,
    pub scene: u8,
    pub source: PathBuf,
    /// The file to play and the number of beats its tags give.
    pub result: Receiver<Result<(PathBuf, Option<u32>), String>>,
}

/// The longest loop a file gives, in beats.
const MAX_BEATS: f64 = 4096.0;

/// The audio files "Add Loop or Audio File…" offers.
const EXTENSIONS: [&str; 8] = ["wav", "aif", "aiff", "caf", "flac", "mp3", "m4a", "ogg"];

/// Whether `region` can be a loop on `track`: audio on audio tracks, notes on the others.
fn fits(p: &Project, track: usize, region: &Region) -> bool {
    p.tracks
        .get(track)
        .is_some_and(|t| (t.kind == TrackKind::Audio) == region.audio.is_some())
}

/// The region selected in the Tracks area.
pub fn selected_region<'a>(p: &'a Project, s: &ViewState) -> Option<&'a Region> {
    let (t, r) = s.tracks.selected?;
    p.tracks.get(t)?.regions.get(r)
}

/// Copies the selected region into a cell.
pub fn add_selected(p: &mut Project, s: &mut ViewState, track: usize, scene: u8) {
    let Some(region) = selected_region(p, s).cloned() else {
        return;
    };
    if !fits(p, track, &region) {
        s.status = Some(tr("Audio loops go on audio tracks, loops of notes on the others").into());
        return;
    }
    // The loop of a looped region is its source, not its repeats.
    let beats = p.region_len_beats(&region).clamp(1.0 / 16.0, MAX_BEATS);
    let cell = LiveCell {
        region,
        mode: Mode::default(),
        beats,
    };
    set_cell(p, track, scene, Some(cell));
}

/// The dialog of "Add Loop or Audio File…".
pub fn dialog() -> FileDialogSpec {
    FileDialogSpec::new(Picker::OpenFile).filter(tr("Audio"), &EXTENSIONS)
}

/// Starts putting the audio file `path` in a cell.
pub fn add_file(p: &Project, s: &mut ViewState, track: usize, scene: u8, path: &Path) {
    if p.tracks.get(track).map(|t| t.kind) != Some(TrackKind::Audio) {
        s.status = Some(tr("Audio loops go on audio tracks, loops of notes on the others").into());
        return;
    }
    let bpm = p.tempo_at(p.position_beats);
    let key = p.key;
    let source = path.to_path_buf();
    let (tx, result) = mpsc::channel();
    let spawned = crate::host::Builder::new()
        .name("prowave-live-add".into())
        .spawn(move || {
            let tags = crate::apple_loops::read_file(&source);
            let plan = crate::loops::adapt::plan(tags.as_ref(), bpm, key);
            let folder = crate::loops::loops_dir();
            let made = crate::loops::adapt::render(&source, plan, &folder);
            let beats = tags.and_then(|t| t.beats);
            let _ = tx.send(made.map(|file| (file, beats)));
        });
    match spawned {
        Ok(_) => s.live.jobs.push(CellJob {
            track,
            scene,
            source: path.to_path_buf(),
            result,
        }),
        Err(e) => s.status = Some(trf("cannot import {}: {}", &[&path.display(), &e])),
    }
}

/// The length of a loop of `seconds` of audio at `bpm`: the tagged beats, else the nearest
/// whole beat when it is close to one.
fn beats_of(seconds: f64, bpm: f64, tagged: Option<u32>) -> f64 {
    let beats = match tagged {
        Some(beats) if beats > 0 => f64::from(beats),
        _ => {
            let exact = seconds * bpm / 60.0;
            let whole = exact.round();
            if whole >= 1.0 && (exact - whole).abs() < 0.25 {
                whole
            } else {
                exact
            }
        }
    };
    beats.clamp(1.0 / 16.0, MAX_BEATS)
}

fn insert(
    p: &mut Project,
    waker: &Waker,
    job: &CellJob,
    file: &Path,
    tagged: Option<u32>,
) -> Result<(), String> {
    let audio = prowave_engine::AudioFile::open(file).map_err(|e| e.to_string())?;
    let seconds = audio.frames as f64 / f64::from(audio.sample_rate.max(1));
    let bpm = f64::from(p.tempo_at(p.position_beats));
    let name = job
        .source
        .file_stem()
        .and_then(|n| n.to_str())
        .unwrap_or("Loop")
        .to_string();
    let region = crate::import::region_at(p, audio, 1.0, name, waker);
    let cell = LiveCell {
        region,
        mode: Mode::default(),
        beats: beats_of(seconds, bpm, tagged),
    };
    set_cell(p, job.track, job.scene, Some(cell));
    Ok(())
}

/// Once per tick: fills the cells whose files are ready. Says whether the song changed.
pub fn poll(p: &mut Project, s: &mut ViewState, waker: &Waker) -> bool {
    let mut changed = false;
    for job in std::mem::take(&mut s.live.jobs) {
        let finished = match job.result.try_recv() {
            Err(TryRecvError::Empty) => {
                s.live.jobs.push(job);
                continue;
            }
            Err(TryRecvError::Disconnected) => Err("the loop could not be read".to_string()),
            Ok(result) => result,
        };
        match finished.and_then(|(file, beats)| insert(p, waker, &job, &file, beats)) {
            Ok(()) => changed = true,
            Err(e) => {
                s.status = Some(trf("cannot import {}: {}", &[&job.source.display(), &e]));
            }
        }
    }
    if !s.live.jobs.is_empty() {
        waker.wake_after(std::time::Duration::from_millis(50));
    }
    changed
}
