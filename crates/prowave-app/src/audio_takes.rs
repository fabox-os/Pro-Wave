//! Audio take folders, as Logic's cycle recording makes them: every pass of the cycle becomes a
//! take, each written to a file of its own that covers exactly the cycle. The region plays the
//! comp: one take's file, or a file made of the comp's stretches, crossfaded where one take
//! gives way to another.

use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use prowave_engine::{AudioFile, TempoMap};

use crate::model::{AudioRegion, CompSegment, Project, Take, TakeFolder};

/// Most passes one recording is cut into.
const MAX_PASSES: usize = 64;
/// A last pass shorter than this (in seconds) is the tail of stopping, not a take.
const MIN_PASS: f64 = 0.1;
/// Longest recording that is cut into takes, in seconds.
pub(crate) const MAX_SECONDS: f64 = 3600.0;
/// Length of the crossfade where the comp goes from one take to another, in seconds.
const FADE: f64 = 0.005;
/// Buckets of a waveform overview.
const PEAKS: usize = 4096;

/// Where a recording and its cycle lie in time, in seconds.
#[derive(Clone, Copy, Debug)]
pub struct Times {
    /// From the start of the cycle to where the recording began; negative when it began
    /// before the cycle.
    pub from_cycle_start: f64,
    /// From where the recording began to the end of the cycle.
    pub first_pass: f64,
    /// The length of the cycle.
    pub cycle: f64,
    /// The part of the cycle that is kept (Autopunch), from and to, from the cycle's start.
    pub window: (f64, f64),
}

/// The stretch of the recording (first frame, frames) and where it goes in its take (frame),
/// for every pass in a recording of `frames` frames.
fn layout(frames: u64, rate: u32, t: Times) -> Vec<(u64, u64, u64)> {
    let f = |secs: f64| (secs.max(0.0) * f64::from(rate)).round() as u64;
    let (cycle, first) = (f(t.cycle), f(t.first_pass));
    if cycle == 0 || first == 0 {
        return Vec::new();
    }
    // A recording begun before the cycle loses what was before it; one begun inside starts
    // part of the way into its take.
    let drop = f(-t.from_cycle_start).min(first);
    let into = f(t.from_cycle_start).min(cycle);
    let mut out = Vec::new();
    let len = first.min(frames).saturating_sub(drop).min(cycle - into);
    out.push((drop, len, into));
    let mut at = first;
    while at < frames && out.len() < MAX_PASSES {
        let len = cycle.min(frames - at);
        if len < f(MIN_PASS) {
            break;
        }
        out.push((at, len, 0));
        at += cycle;
    }
    out
}

/// The part of each pass inside the window, with its place in a take as long as the window.
/// Passes with nothing in it are dropped.
fn windowed(passes: Vec<(u64, u64, u64)>, from: u64, to: u64, least: u64) -> Vec<(u64, u64, u64)> {
    passes
        .into_iter()
        .filter_map(|(src, len, into)| {
            let start = into.max(from);
            let end = (into + len).min(to);
            (end > start && end - start >= least.min(to - from))
                .then(|| (src + (start - into), end - start, start - from))
        })
        .collect()
}

/// Cuts the recording in `file`, whose first `skip` frames are the devices' delay, into the
/// takes of a cycle recording, written next to it. `None` when the cycle never came round:
/// the recording is then an ordinary one. The takes cover the window, and there may be fewer
/// than two of them when the recording stopped before reaching it.
pub fn split_passes(
    file: &AudioFile,
    skip: u64,
    times: Times,
    dir: &Path,
    name: &str,
) -> Result<Option<Vec<AudioFile>>, String> {
    let frames = file.frames.saturating_sub(skip);
    let passes = layout(frames, file.sample_rate, times);
    if passes.len() < 2 {
        return Ok(None);
    }
    let at =
        |secs: f64| (secs.clamp(0.0, times.cycle) * f64::from(file.sample_rate)).round() as u64;
    let (from, to) = (at(times.window.0), at(times.window.1));
    let passes = windowed(passes, from, to, at(MIN_PASS));
    let samples = file
        .read_stereo_up_to(MAX_SECONDS, |_, _| true)
        .map_err(|e| e.to_string())?
        .unwrap_or_default();
    let length = to.saturating_sub(from) as usize;
    let mut out = Vec::new();
    for (k, &(from, len, into)) in passes.iter().enumerate() {
        let mut take = vec![0.0f32; length * 2];
        let src = ((skip + from) as usize * 2).min(samples.len());
        let end = (src + len as usize * 2).min(samples.len());
        let dst = (into as usize * 2).min(take.len());
        let n = (end - src).min(take.len() - dst);
        take[dst..dst + n].copy_from_slice(&samples[src..src + n]);
        out.push(write(
            dir,
            &format!("{name} take {}", k + 1),
            &take,
            file.sample_rate,
        )?);
    }
    Ok(Some(out))
}

/// Writes `stereo` to a new file in `dir` named after `stem`.
pub(crate) fn write(
    dir: &Path,
    stem: &str,
    stereo: &[f32],
    rate: u32,
) -> Result<AudioFile, String> {
    let path = free_path(dir, stem);
    prowave_engine::write_wav(&path, stereo, rate).map_err(|e| e.to_string())?;
    AudioFile::open(&path).map_err(|e| e.to_string())
}

fn free_path(dir: &Path, stem: &str) -> PathBuf {
    (1..)
        .map(|n| match n {
            1 => dir.join(format!("{stem}.wav")),
            n => dir.join(format!("{stem} {n}.wav")),
        })
        .find(|p| !p.exists())
        .unwrap_or_else(|| dir.join(format!("{stem}.wav")))
}

/// A region playing the whole of `file`, its overview made at once (takes are short).
pub fn region_of(file: AudioFile) -> AudioRegion {
    let peaks = Arc::new(OnceLock::new());
    if let Ok(found) = file.peaks(PEAKS) {
        let _ = peaks.set(found);
    }
    AudioRegion::whole(file, peaks)
}

/// Whether the folder holds audio takes.
pub fn has_audio(folder: &TakeFolder) -> bool {
    folder.takes.iter().any(|t| t.audio.is_some())
}

/// A folder of audio takes that are `len` beats long, playing the last one.
pub fn folder(files: Vec<AudioFile>, len: f32) -> TakeFolder {
    let takes = files
        .into_iter()
        .map(|file| Take {
            audio: Some(region_of(file)),
            ..Take::default()
        })
        .collect();
    TakeFolder::new(takes, len)
}

/// The one take the whole comp plays, if it is one.
fn only_take(comp: &[CompSegment]) -> Option<usize> {
    let first = comp.first()?.take;
    comp.iter().all(|s| s.take == first).then_some(first)
}

/// The samples of the comp: each stretch from its take, with a crossfade at each change.
/// `frame_at` turns a beat of the folder into a frame.
fn mix(
    comp: &[CompSegment],
    takes: &[Vec<f32>],
    frames: usize,
    rate: u32,
    frame_at: &dyn Fn(f32) -> usize,
) -> Vec<f32> {
    let mut out = vec![0.0f32; frames * 2];
    let half = ((FADE * f64::from(rate)) as usize / 2).max(1);
    for (k, seg) in comp.iter().enumerate() {
        let Some(take) = takes.get(seg.take) else {
            continue;
        };
        let (start, end) = (
            frame_at(seg.start).min(frames),
            frame_at(seg.end).min(frames),
        );
        // Each side of a change reaches half a fade into the other.
        let fade_in = k > 0 && comp[k - 1].take != seg.take;
        let fade_out = comp.get(k + 1).is_some_and(|n| n.take != seg.take);
        let from = if fade_in {
            start.saturating_sub(half)
        } else {
            start
        };
        let to = if fade_out {
            (end + half).min(frames)
        } else {
            end
        };
        for f in from..to {
            let mut gain = 1.0f32;
            if fade_in && f < start + half {
                gain *= (f + half - start) as f32 / (2 * half) as f32;
            }
            if fade_out && f + half >= end {
                gain *= (end + half - f) as f32 / (2 * half) as f32;
            }
            for c in 0..2 {
                out[2 * f + c] += take.get(2 * f + c).copied().unwrap_or(0.0) * gain;
            }
        }
    }
    out
}

/// What the region of an audio take folder starting at beat `start` plays.
pub fn comp_audio(
    folder: &TakeFolder,
    start: f64,
    tempo: &TempoMap,
) -> Result<Option<AudioRegion>, String> {
    if let Some(take) = only_take(&folder.comp) {
        return Ok(folder.takes.get(take).and_then(|t| t.audio.clone()));
    }
    let Some(first) = folder.takes.iter().find_map(|t| t.audio.as_ref()) else {
        return Ok(None);
    };
    let (rate, frames) = (first.file.sample_rate, first.file.frames as usize);
    let dir = first
        .file
        .path
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_default();
    let mut takes = Vec::with_capacity(folder.takes.len());
    for take in &folder.takes {
        let samples = match &take.audio {
            Some(a) if a.file.sample_rate == rate => a
                .file
                .read_stereo_up_to(MAX_SECONDS, |_, _| true)
                .map_err(|e| e.to_string())?
                .unwrap_or_default(),
            _ => Vec::new(),
        };
        takes.push(samples);
    }
    let origin = tempo.seconds_at(start);
    let frame_at = |beat: f32| {
        let secs = tempo.seconds_at(start + f64::from(beat)) - origin;
        (secs.max(0.0) * f64::from(rate)).round() as usize
    };
    let mixed = mix(&folder.comp, &takes, frames, rate, &frame_at);
    let dir = if dir.as_os_str().is_empty() {
        crate::project_io::recordings_dir()
    } else {
        dir
    };
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    Ok(Some(region_of(write(&dir, "Comp", &mixed, rate)?)))
}

/// Makes region `r` of track `t` play its folder's comp. A MIDI folder's notes are the comp.
/// Returns what went wrong when the comp's sound could not be made.
pub fn apply(p: &mut Project, t: usize, r: usize) -> Option<String> {
    let tempo = p.tempo_map();
    let region = p.tracks.get(t).and_then(|t| t.regions.get(r))?;
    let folder = region.folder.as_ref()?;
    let audio = if has_audio(folder) {
        match comp_audio(folder, p.region_start_beats(region), &tempo) {
            Ok(audio) => audio,
            Err(e) => return Some(e),
        }
    } else {
        None
    };
    let region = &mut p.tracks[t].regions[r];
    if let Some(folder) = &region.folder {
        folder.apply(&mut region.notes, &mut region.controls);
    }
    if audio.is_some() {
        region.audio = audio;
    }
    p.song_rev += 1;
    None
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    const RATE: u32 = 1000;

    #[test]
    fn autopunch_keeps_only_the_window_of_each_pass() {
        let passes = vec![(0, 1500, 500), (1500, 2000, 0), (3500, 200, 0)];
        assert_eq!(
            windowed(passes, 1000, 1500, 100),
            vec![(500, 500, 0), (2500, 500, 0)],
            "the last pass stopped before the window"
        );
    }

    #[test]
    fn a_recording_is_cut_where_the_cycle_comes_round() {
        let inside = Times {
            from_cycle_start: 0.5,
            first_pass: 1.5,
            cycle: 2.0,
            window: (0.0, 2.0),
        };
        // Started a quarter of the way into the cycle, two full passes and a bit.
        assert_eq!(
            layout(5700, RATE, inside),
            vec![
                (0, 1500, 500),
                (1500, 2000, 0),
                (3500, 2000, 0),
                (5500, 200, 0)
            ]
        );
        // The tail of stopping is no take.
        assert_eq!(layout(3550, RATE, inside).len(), 2);
        assert_eq!(layout(1200, RATE, inside), vec![(0, 1200, 500)]);
        let before = Times {
            from_cycle_start: -1.0,
            first_pass: 3.0,
            cycle: 2.0,
            window: (0.0, 2.0),
        };
        assert_eq!(
            layout(5000, RATE, before),
            vec![(1000, 2000, 0), (3000, 2000, 0)]
        );
    }

    /// Two takes of 2 s each, cut from a recording whose level says which pass it is.
    fn takes(dir: &Path) -> Vec<AudioFile> {
        let mut rec = vec![0.25f32; 2 * 2000 * 2];
        rec.extend(vec![0.5f32; 2 * 2000 * 2]);
        let path = dir.join("rec.wav");
        prowave_engine::write_wav(&path, &rec, 2000).unwrap();
        let file = AudioFile::open(&path).unwrap();
        let times = Times {
            from_cycle_start: 0.0,
            first_pass: 2.0,
            cycle: 2.0,
            window: (0.0, 2.0),
        };
        split_passes(&file, 0, times, dir, "Vox").unwrap().unwrap()
    }

    #[test]
    fn each_pass_becomes_a_take_and_the_comp_plays_their_stretches() {
        let dir = tempfile::tempdir().unwrap();
        let files = takes(dir.path());
        assert_eq!(files.len(), 2);
        assert_eq!(files[0].frames, 4000);
        let level = |a: &AudioRegion, frame: usize| a.file.read_stereo().unwrap()[2 * frame];
        // Two seconds at 120 BPM are four beats.
        let mut f = folder(files, 4.0);
        let tempo = Project::empty().tempo_map();
        let last = comp_audio(&f, 0.0, &tempo).unwrap().unwrap();
        assert_eq!(level(&last, 100), 0.5);
        f.swipe(0, 0.0, 2.0);
        let comp = comp_audio(&f, 0.0, &tempo).unwrap().unwrap();
        assert_eq!(comp.file.frames, 4000);
        assert!((level(&comp, 100) - 0.25).abs() < 1e-6);
        assert!((level(&comp, 3000) - 0.5).abs() < 1e-6);
        // Half way through the crossfade, half of each.
        assert!((level(&comp, 2000) - 0.375).abs() < 0.02);
    }
}
