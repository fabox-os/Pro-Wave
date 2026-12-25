//! Smart Tempo (Logic: Smart Tempo and its editor): finding the tempo of recorded audio and
//! making the project follow it, with the tempo changes inside a recording, from one region or
//! from all the audio of the project together (multitrack). The Smart Tempo Editor shows the
//! beats found over the waveform and lets you fix what the analysis got wrong (twice or half
//! the tempo, which beat is the downbeat) before applying it. Files are read on their own
//! threads, so the window does not freeze on a long recording.
//!
//! Adapting the project's tempo keeps audio where it is in time: audio regions are moved to
//! the bars that now fall under them, as in Logic, so the recordings still play together.
use crate::i18n::tr;
pub use crate::model::Project;
use crate::smart_tempo_beats::Beats;
pub use crate::smart_tempo_editor::Editor;
use crate::ViewState;
use prowave_engine::Analysis;
use std::path::PathBuf;
use std::sync::mpsc::channel;
use std::sync::mpsc::Receiver;

use crate::i18n::trf;
use crate::model::TempoPoint;
use crate::model::MAX_BPM;
use crate::model::MIN_BPM;
use crate::waker::Waker;
use prowave_engine::AudioFile;
use prowave_engine::STRENGTH_RATE;
use std::sync::mpsc::TryRecvError;
/// What to do with an analysis when it comes back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Use {
    /// Say the tempo.
    Tell,
    /// Make the project follow the region.
    Adapt,
    /// Show it in the Smart Tempo Editor.
    Editor,
}

/// An analysis of one region's file in progress.
pub struct Job {
    pub track: usize,
    pub region: usize,
    pub path: PathBuf,
    pub used: Use,
    pub result: Receiver<Result<Analysis, String>>,
}

/// The analysis of all audio regions together, in progress.
pub struct AllJob {
    pub result: Receiver<Result<Analysis, String>>,
}

/// Opens the Smart Tempo Editor window on region `region` of track `track`.
pub fn open_editor(p: &Project, s: &mut ViewState, track: usize, region: usize) {
    if audio_of(p, track, region).is_none() {
        s.status = Some(tr("Smart Tempo: this region has no recorded audio").into());
        return;
    }
    load(p, s, track, region);
    s.tracks.tempo_editor.window = true;
}

/// Puts region `region` of track `track` in the editor (the window stays as it was) and reads
/// its beats.
pub fn load(p: &Project, s: &mut ViewState, track: usize, region: usize) {
    let Some(a) = audio_of(p, track, region) else {
        return;
    };
    let old = std::mem::take(&mut s.tracks.tempo_editor);
    s.tracks.tempo_editor = Editor {
        target: Some((track, region, a.file.path.clone())),
        found: Beats::new(Vec::new()),
        waiting: true,
        window: old.window,
        multitrack: old.multitrack,
        multi: old.multi,
        ..Editor::default()
    };
    start_with(p, s, track, region, Use::Editor);
}

pub fn audio_of(p: &Project, t: usize, r: usize) -> Option<&crate::model::AudioRegion> {
    p.tracks.get(t)?.regions.get(r)?.audio.as_ref()
}

pub fn start_with(p: &Project, s: &mut ViewState, track: usize, region: usize, used: Use) {
    let Some(audio) = audio_of(p, track, region) else {
        s.status = Some(tr("Smart Tempo: this region has no recorded audio").into());
        return;
    };
    // The analysis reads the whole recording, which a piece of a split does not play.
    if audio.plays_part() {
        s.status = Some(tr("This region plays only part of its recording, which this command cannot handle yet").into());
        return;
    }
    let jobs = &mut s.tracks.tempo_jobs;
    if jobs
        .iter()
        .any(|j| (j.track, j.region, j.used) == (track, region, used))
    {
        return;
    }
    let file = audio.file.clone();
    let path = file.path.clone();
    let (tx, result) = channel();
    let spawned = std::thread::Builder::new()
        .name("prowave-smart-tempo".into())
        .spawn(move || {
            let _ = tx.send(file.analyze().map_err(|e| e.to_string()));
        });
    match spawned {
        Ok(_) => {
            jobs.push(Job {
                track,
                region,
                path,
                used,
                result,
            });
            s.status = Some(tr("Smart Tempo: analysing…").into());
        }
        Err(e) => s.status = Some(format!("cannot start the Smart Tempo analysis: {e}")),
    }
}

/// Starts reading the audio of region `region` of track `track` for its tempo. `adapt` also
/// makes the project follow it when it is found.
pub fn start(p: &Project, s: &mut ViewState, track: usize, region: usize, adapt: bool) {
    let used = if adapt { Use::Adapt } else { Use::Tell };
    start_with(p, s, track, region, used);
}

/// The longest stretch of the song analysed together, in seconds.
const MAX_SONG_SECONDS: f64 = 1800.0;

/// Reads the audio regions of the tracks `wanted` keeps, heard together, on a thread.
/// `None` when there is no audio to read.
pub fn spawn_together(
    p: &Project,
    wanted: impl Fn(usize) -> bool,
) -> Option<Receiver<Result<Analysis, String>>> {
    let map = p.tempo_map();
    let files: Vec<(AudioFile, f64)> = p
        .tracks
        .iter()
        .enumerate()
        .filter(|(i, t)| !t.mute && wanted(*i))
        .flat_map(|(_, t)| t.regions.iter())
        .filter(|r| !r.params.mute)
        // A piece of a split is left out: its file is read from the start, not from the piece.
        .filter_map(|r| {
            let a = r.audio.as_ref().filter(|a| !a.plays_part())?;
            Some((a.file.clone(), map.seconds_at(p.region_start_beats(r))))
        })
        .collect();
    if files.is_empty() {
        return None;
    }
    let (tx, result) = channel();
    std::thread::Builder::new()
        .name("prowave-smart-tempo-all".into())
        .spawn(move || {
            let _ = tx.send(analyze_together(&files));
        })
        .ok()?;
    Some(result)
}

/// Starts the multitrack analysis: every audio region of the project, heard together.
pub fn start_all(p: &Project, s: &mut ViewState) {
    if s.tracks.tempo_all.is_some() {
        return;
    }
    match spawn_together(p, |_| true) {
        Some(result) => {
            s.tracks.tempo_all = Some(AllJob { result });
            s.status = Some(tr("Smart Tempo: analysing all audio…").into());
        }
        None => s.status = Some(tr("Smart Tempo: the project has no audio regions").into()),
    }
}

/// The onset strengths of the files added at their places in the song (seconds) and analysed
/// as one: the beats are then in seconds from the start of the song.
fn analyze_together(files: &[(AudioFile, f64)]) -> Result<Analysis, String> {
    let mut sum: Vec<f32> = Vec::new();
    let limit = (MAX_SONG_SECONDS * STRENGTH_RATE) as usize;
    // Regions of the same file (a loop repeated) are read once.
    let mut read: std::collections::HashMap<&std::path::Path, Analysis> = Default::default();
    for (file, at) in files {
        if !read.contains_key(file.path.as_path()) {
            let found = file.analyze().map_err(|e| e.to_string())?;
            read.insert(file.path.as_path(), found);
        }
        let found = &read[file.path.as_path()];
        let offset = (at.max(0.0) * STRENGTH_RATE).round() as usize;
        if offset >= limit {
            continue;
        }
        let end = (offset + found.strength.len()).min(limit);
        if sum.len() < end {
            sum.resize(end, 0.0);
        }
        for (i, v) in found.strength.iter().take(end - offset).enumerate() {
            sum[offset + i] += v;
        }
    }
    Ok(Analysis::from_strength(sum))
}

/// How sure the analysis has to be before its tempo is offered.
const MIN_CONFIDENCE: f64 = 0.2;

/// Makes the project's tempo follow `beats` (seconds from the start of the song): the first
/// beat lands on the nearest bar line, each bar after it gets the tempo of its beats, and the
/// audio regions stay where they are in time. Returns the tempo of the first bar.
pub fn fit_tempo(p: &mut Project, beats: &[f64]) -> Option<f32> {
    let mut beats: Vec<f64> = beats
        .iter()
        .copied()
        .filter(|b| b.is_finite() && *b >= 0.0)
        .collect();
    if beats.len() < 2 {
        return None;
    }
    let old = p.tempo_map();
    // Where the audio is now, in seconds.
    let mut places: Vec<(usize, usize, f64, f64)> = Vec::new();
    for (t, track) in p.tracks.iter().enumerate() {
        for (r, region) in track.regions.iter().enumerate() {
            if region.audio.is_some() {
                places.push((
                    t,
                    r,
                    old.seconds_at(p.region_start_beats(region)),
                    old.seconds_at(p.region_end_beats(region)),
                ));
            }
        }
    }
    let t0 = beats[0];
    // The bar line nearest the first beat (not the song's start unless the beat is there).
    let mut bar = p.beats_to_bar(old.beat_at(t0)).round();
    if bar < 1.0 && t0 > 0.02 {
        bar = 1.0;
    }
    // A pickup from a whole beat before the bar line, as late as can be, at a tempo inside the
    // limits, brings the bar line to the first beat.
    let pickup = |kb: f64| -> Option<(f64, f32)> {
        if kb <= 0.0 {
            return Some((0.0, 0.0));
        }
        let mut kp = kb - 1.0;
        while kp >= 0.0 {
            let gap = t0 - old.seconds_at(kp);
            if gap > 0.0 {
                let bpm = (60.0 * (kb - kp) / gap) as f32;
                if bpm <= MAX_BPM {
                    return (bpm >= MIN_BPM).then_some((kp, bpm));
                }
            }
            kp -= 1.0;
        }
        None
    };
    let found = (0..4)
        .map(|k| p.bar_to_beats(bar + f64::from(k)))
        .find_map(|kb| pickup(kb).map(|x| (kb, x)));
    // When no pickup fits (the first beat is too near the song's start), all the audio moves
    // later together, by less than a bar, so that the first beat is on the next bar line.
    let mut shift = 0.0;
    let (kb, (kp, pickup_bpm)) = match found {
        Some(x) => x,
        None => {
            let kb = p.bar_to_beats(p.beats_to_bar(old.beat_at(t0)).ceil().max(1.0));
            shift = old.seconds_at(kb) - t0;
            for b in &mut beats {
                *b += shift;
            }
            (kb, (kb, 0.0))
        }
    };
    let has_pickup = found.is_some() && kb > 0.0;
    let num = usize::from(
        p.signature_of_bar(p.beats_to_bar(kb).round() as u32)
            .0
            .max(1),
    );
    let round = |bpm: f32| ((bpm * 100.0).round() / 100.0).clamp(MIN_BPM, MAX_BPM);
    // The tempo of each bar from its beats.
    let mut bars: Vec<(f64, f32)> = Vec::new();
    let mut i = 0;
    while i + 1 < beats.len() {
        let end = (i + num).min(beats.len() - 1);
        let span = beats[end] - beats[i];
        if span > 0.0 {
            bars.push((
                kb + i as f64,
                round((60.0 * (end - i) as f64 / span) as f32),
            ));
        }
        i += num;
    }
    // A steady recording gets one tempo.
    let mut sorted: Vec<f32> = bars.iter().map(|b| b.1).collect();
    sorted.sort_by(f32::total_cmp);
    let median = *sorted.get(sorted.len() / 2)?;
    if bars.iter().all(|b| (b.1 - median).abs() <= 0.5) {
        bars = vec![(kb, median)];
    }
    // The new tempo: what was before the pickup, the pickup, then the bars.
    let mut changes: Vec<TempoPoint> = p
        .tempo_changes
        .iter()
        .copied()
        .filter(|c| c.beat < kp - 1e-6)
        .collect();
    let mut points = Vec::new();
    if has_pickup {
        points.push((kp, round(pickup_bpm)));
    }
    points.extend(bars.iter().copied());
    for (beat, bpm) in points {
        if beat <= 1e-6 {
            p.tempo = bpm;
            p.tempo_ramp = false;
        } else if changes
            .last()
            .map_or((p.tempo - bpm).abs() > 0.05, |c| (c.bpm - bpm).abs() > 0.05)
        {
            changes.push(TempoPoint {
                beat,
                bpm,
                ramp: false,
            });
        }
    }
    p.tempo_changes = changes;
    // The audio back where it was in time.
    let new = p.tempo_map();
    for (t, r, start, end) in places {
        let (start, end) = (start + shift, end + shift);
        let start_bar = p.beats_to_bar(new.beat_at(start)) as f32 + 1.0;
        let end_bar = p.beats_to_bar(new.beat_at(end)) as f32 + 1.0;
        let region = &mut p.tracks[t].regions[r];
        region.start_bar = start_bar;
        region.len_bars = (end_bar - start_bar).max(1.0 / 64.0);
    }
    p.song_rev += 1;
    Some(bars[0].1)
}

/// Applies the analyses that have finished. Call once per frame.
pub fn poll(waker: &Waker, p: &mut Project, s: &mut ViewState) {
    poll_all(p, s);
    if s.tracks.tempo_jobs.is_empty() {
        return;
    }
    let mut finished = Vec::new();
    s.tracks
        .tempo_jobs
        .retain(|job| match job.result.try_recv() {
            Err(TryRecvError::Empty) => true,
            Err(TryRecvError::Disconnected) => false,
            Ok(result) => {
                finished.push((job.track, job.region, job.path.clone(), job.used, result));
                false
            }
        });
    let mut message = None;
    for (track, region, path, used, result) in finished {
        // The project may have changed while the file was being read.
        let Some(r) = p
            .tracks
            .get(track)
            .and_then(|t| t.regions.get(region))
            .filter(|r| r.audio.as_ref().is_some_and(|a| a.file.path == path))
        else {
            continue;
        };
        let s0 = p.tempo_map().seconds_at(p.region_start_beats(r));
        if used == Use::Editor {
            let e = &mut s.tracks.tempo_editor;
            if e.target.as_ref() == Some(&(track, region, path.clone())) {
                e.waiting = false;
                if let Ok(found) = &result {
                    e.found = Beats::new(found.beats.clone());
                    e.confidence = found.tempo.map_or(0.0, |t| t.confidence);
                }
            }
            message = match result {
                Err(e) => Some(trf(
                    "Smart Tempo: cannot read {}: {}",
                    &[&path.display(), &e],
                )),
                Ok(_) => None,
            };
            continue;
        }
        message = Some(match result {
            Err(e) => trf("Smart Tempo: cannot read {}: {}", &[&path.display(), &e]),
            Ok(found) => match found.tempo.filter(|t| t.confidence >= MIN_CONFIDENCE) {
                None => tr("Smart Tempo: no steady tempo found").to_string(),
                Some(t) if used == Use::Tell => {
                    let bpm = ((t.bpm * 100.0).round() / 100.0) as f32;
                    trf("Smart Tempo: this region is at {} BPM", &[&bpm])
                }
                Some(_) => {
                    let beats: Vec<f64> = found.beats.iter().map(|b| s0 + b).collect();
                    match fit_tempo(p, &beats) {
                        Some(bpm) => trf("Smart Tempo: the project tempo is now {} BPM", &[&bpm]),
                        None => tr("Smart Tempo: no steady tempo found").to_string(),
                    }
                }
            },
        });
    }
    if s.tracks.tempo_jobs.is_empty() {
        s.status = message;
    } else {
        waker.wake_after(std::time::Duration::from_millis(100));
    }
}

fn poll_all(p: &mut Project, s: &mut ViewState) {
    let Some(job) = &s.tracks.tempo_all else {
        return;
    };
    let result = match job.result.try_recv() {
        Err(TryRecvError::Empty) => return,
        Err(TryRecvError::Disconnected) => {
            s.tracks.tempo_all = None;
            return;
        }
        Ok(r) => r,
    };
    s.tracks.tempo_all = None;
    s.status = Some(match result {
        Err(e) => trf("Smart Tempo: {}", &[&e]),
        Ok(found) => match found.tempo.filter(|t| t.confidence >= MIN_CONFIDENCE) {
            None => tr("Smart Tempo: no steady tempo found").to_string(),
            Some(_) => match fit_tempo(p, &found.beats) {
                Some(bpm) => trf("Smart Tempo: the project tempo is now {} BPM", &[&bpm]),
                None => tr("Smart Tempo: no steady tempo found").to_string(),
            },
        },
    });
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests;
