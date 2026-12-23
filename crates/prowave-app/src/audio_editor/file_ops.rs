//! The Audio File Editor's selection, anchor and backup, and the edits it writes. An edit never
//! changes the recording: it writes a new file and the region plays that one.
use crate::flex_edit::{audio_of, file_origin};
use crate::i18n::{tr, trf};
use crate::model::{AudioBackup, Project};
use crate::UiState;
use prowave_engine::AudioFile;
use std::ops::Range;
use std::path::{Path, PathBuf};

/// The longest recording the editor rewrites, in seconds.
const MAX_EDIT_SECONDS: f64 = 600.0;
/// Below this level a stretch counts as silence (-60 dB).
const SILENCE: f32 = 0.001;
const EPS: f64 = 1e-4;

/// A region and track index.
pub(crate) type At = (usize, usize);

/// A change to a part of a recording.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Edit {
    Normalize,
    /// In dB.
    Gain(f32),
    FadeIn,
    FadeOut,
    Silence,
    Invert,
    Reverse,
    RemoveDc,
}

/// Applies `edit` to the frames `range` of interleaved stereo.
pub(crate) fn process(stereo: &mut [f32], range: Range<usize>, edit: Edit) {
    let frames = stereo.len() / 2;
    let range = range.start.min(frames)..range.end.min(frames);
    let part = &mut stereo[range.start * 2..range.end.max(range.start) * 2];
    let n = part.len() / 2;
    if n == 0 {
        return;
    }
    let ramp = |i: usize| i as f32 / (n - 1).max(1) as f32;
    match edit {
        Edit::Normalize => {
            let peak = part.iter().fold(0.0f32, |m, x| m.max(x.abs()));
            if peak > 0.0 {
                part.iter_mut().for_each(|x| *x /= peak);
            }
        }
        Edit::Gain(db) => {
            let by = 10f32.powf(db / 20.0);
            part.iter_mut().for_each(|x| *x *= by);
        }
        Edit::FadeIn => fade(part, ramp),
        Edit::FadeOut => fade(part, |i| 1.0 - ramp(i)),
        Edit::Silence => part.fill(0.0),
        Edit::Invert => part.iter_mut().for_each(|x| *x = -*x),
        Edit::Reverse => {
            let (pairs, _) = part.as_chunks_mut::<2>();
            pairs.reverse();
        }
        Edit::RemoveDc => {
            for side in 0..2 {
                let channel = part.iter().skip(side).step_by(2);
                let mean = channel.map(|&x| f64::from(x)).sum::<f64>() / n as f64;
                for x in part.iter_mut().skip(side).step_by(2) {
                    *x -= mean as f32;
                }
            }
        }
    }
}

fn fade(part: &mut [f32], level: impl Fn(usize) -> f32) {
    for (i, frame) in part.as_chunks_mut::<2>().0.iter_mut().enumerate() {
        let by = level(i);
        frame[0] *= by;
        frame[1] *= by;
    }
}

/// The recording's rate, its length and the part the region plays, in seconds.
pub(crate) fn extent(p: &Project, (t, r): At) -> Option<(f64, f64, (f64, f64))> {
    let a = audio_of(p, t, r)?;
    let sr = f64::from(a.file.sample_rate.max(1));
    let (start, len) = a.part();
    let part = (start as f64 / sr, (start + len) as f64 / sr);
    Some((sr, a.file.frames as f64 / sr, part))
}

/// What the commands work on: the selection, else what the region plays.
pub(crate) fn chosen(p: &Project, s: &UiState, at: At) -> Option<(f64, f64)> {
    let (_, total, part) = extent(p, at)?;
    let selection = s.audio_editor.selection_of(audio_of(p, at.0, at.1)?);
    let (from, to) = selection.unwrap_or(part);
    Some((from.clamp(0.0, total), to.clamp(from.max(0.0), total)))
}

pub(crate) fn select(p: &Project, s: &mut UiState, at: At, from: f64, to: f64) {
    let Some((_, total, _)) = extent(p, at) else {
        return;
    };
    let Some(a) = audio_of(p, at.0, at.1) else {
        return;
    };
    let from = from.clamp(0.0, total);
    s.audio_editor.selection = Some((a.file.path.clone(), from, to.clamp(from, total)));
}

/// Where second `secs` of the region's recording is in the song, in beats.
pub(crate) fn beat_of(p: &Project, (t, r): At, secs: f64) -> f64 {
    let map = p.tempo_map();
    map.beat_at(map.seconds_at(file_origin(p, t, r)) + secs)
}

/// The second of the recording the region's anchor marks: its start unless moved.
pub(crate) fn anchor(p: &Project, (t, r): At) -> f64 {
    let Some((sr, total, part)) = extent(p, (t, r)) else {
        return 0.0;
    };
    let anchor = p.tracks[t].regions[r].extra.anchor;
    anchor.map_or(part.0, |frames| (frames as f64 / sr).min(total))
}

/// Moves the anchor to `secs`. Unless the position is locked, the region moves so the anchor
/// stays where it was in the song.
pub(crate) fn move_anchor(p: &mut Project, at: At, secs: f64, locked: bool) {
    let Some((sr, total, _)) = extent(p, at) else {
        return;
    };
    let secs = secs.clamp(0.0, total);
    let was = anchor(p, at);
    let start = p.region_start_beats(&p.tracks[at.0].regions[at.1]);
    if !locked {
        let map = p.tempo_map();
        let moved = map.beat_at((map.seconds_at(start) + was - secs).max(0.0));
        let bar = p.beats_to_bar(moved) as f32 + 1.0;
        p.tracks[at.0].regions[at.1].start_bar = bar;
    }
    p.tracks[at.0].regions[at.1].extra.anchor = Some((secs * sr).round() as u64);
    p.song_rev += 1;
}

/// Plays the recording between two of its seconds, as the region places it.
pub(crate) fn play(p: &mut Project, at: At, from: f64, to: f64) {
    let (start, end) = (beat_of(p, at, from), beat_of(p, at, to));
    if end <= start {
        return;
    }
    (p.cycle_start, p.cycle_end, p.cycle) = (start.max(0.0), end, true);
    (p.position_beats, p.playing) = (start.max(0.0), true);
}

/// The transients of the recording with its two ends, in seconds, in order.
pub(crate) fn bounds(p: &Project, at: At, transient_beats: &[f64]) -> Vec<f64> {
    let Some((_, total, _)) = extent(p, at) else {
        return Vec::new();
    };
    let map = p.tempo_map();
    let origin = map.seconds_at(file_origin(p, at.0, at.1));
    let mut list: Vec<f64> = transient_beats
        .iter()
        .map(|&beat| map.seconds_at(beat) - origin)
        .filter(|secs| *secs > EPS && *secs < total - EPS)
        .collect();
    list.push(0.0);
    list.push(total);
    list.sort_by(f64::total_cmp);
    list.dedup_by(|a, b| (*a - *b).abs() < EPS);
    list
}

/// The bound after `x` (or before it).
pub(crate) fn step(bounds: &[f64], x: f64, forward: bool) -> Option<f64> {
    if forward {
        bounds.iter().copied().find(|&b| b > x + EPS)
    } else {
        bounds.iter().rev().copied().find(|&b| b < x - EPS)
    }
}

/// The whole recording of the region, when it is short enough to work on.
fn read(p: &Project, at: At) -> Result<(AudioFile, Vec<f32>), &'static str> {
    let a = audio_of(p, at.0, at.1).ok_or_else(|| tr("This region has no recorded audio"))?;
    if a.file.duration_secs() > MAX_EDIT_SECONDS {
        return Err(tr("The recording is too long for this command"));
    }
    let pcm = a
        .file
        .read_stereo_up_to(MAX_EDIT_SECONDS, |_, _| true)
        .ok()
        .flatten()
        .ok_or_else(|| tr("The recording could not be read"))?;
    Ok((a.file.clone(), pcm))
}

/// A new file next to the other edits of this session, named after `source`.
fn new_path(source: &Path) -> std::io::Result<PathBuf> {
    let dir = crate::project_io::session_media_dir().join("edits");
    std::fs::create_dir_all(&dir)?;
    let stem = source
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Audio");
    let stem: String = stem.chars().take(80).collect();
    let stem = stem.split(" edit ").next().unwrap_or("Audio");
    for n in 1..10_000 {
        let path = dir.join(format!("{stem} edit {n}.wav"));
        if !path.exists() {
            return Ok(path);
        }
    }
    Err(std::io::Error::other("too many edits of one file"))
}

fn write(source: &AudioFile, pcm: &[f32]) -> Result<AudioFile, &'static str> {
    let failed = || tr("The new file could not be written");
    let path = new_path(&source.path).map_err(|_| failed())?;
    prowave_engine::write_wav(&path, pcm, source.sample_rate).map_err(|_| failed())?;
    AudioFile::open(&path).map_err(|_| failed())
}

/// Points the region at `file`, keeping the frames it plays.
fn replace(p: &mut Project, (t, r): At, file: AudioFile) {
    let Some(a) = p.tracks[t].regions[r].audio.as_mut() else {
        return;
    };
    let fresh = crate::import::audio_region(file, &crate::waker::Waker::default());
    (a.file, a.peaks) = (fresh.file, fresh.peaks);
    a.follow = None;
    p.song_rev += 1;
}

/// Why the recording cannot be rewritten: a Flex edit plays a sound made from it.
fn refused(p: &Project, at: At) -> Option<&'static str> {
    let a = audio_of(p, at.0, at.1)?;
    a.flex
        .is_some()
        .then(|| tr("Remove the Flex edits before changing the audio file"))
}

/// Writes a copy of the recording with `edit` applied to what is chosen, and plays it.
pub(crate) fn apply(p: &mut Project, s: &mut UiState, at: At, edit: Edit) {
    let done = (|| {
        if let Some(why) = refused(p, at) {
            return Err(why);
        }
        let (from, to) = chosen(p, s, at).ok_or_else(|| tr("This region has no recorded audio"))?;
        let (file, mut pcm) = read(p, at)?;
        let sr = f64::from(file.sample_rate.max(1));
        let range = (from * sr).round() as usize..(to * sr).round() as usize;
        process(&mut pcm, range, edit);
        let made = write(&file, &pcm)?;
        replace(p, at, made);
        // The selection stays on the same frames of the new file.
        select(p, s, at, from, to);
        Ok(())
    })();
    if let Err(why) = done {
        s.status = Some(why.into());
    }
}

/// Writes the chosen frames to a file of their own.
fn write_part(p: &Project, s: &UiState, at: At) -> Result<(AudioFile, f64), &'static str> {
    let (from, to) = chosen(p, s, at).ok_or_else(|| tr("This region has no recorded audio"))?;
    let (file, pcm) = read(p, at)?;
    let sr = f64::from(file.sample_rate.max(1));
    let frames = pcm.len() / 2;
    let start = ((from * sr).round() as usize).min(frames);
    let end = ((to * sr).round() as usize).clamp(start, frames);
    if start == end {
        return Err(tr("Nothing is selected"));
    }
    Ok((write(&file, &pcm[start * 2..end * 2])?, from))
}

/// Trim: a new file of what is chosen, which the region plays where it was in the song.
pub(crate) fn trim_file(p: &mut Project, s: &mut UiState, at: At) {
    if let Some(why) = refused(p, at) {
        s.status = Some(why.into());
        return;
    }
    match write_part(p, s, at) {
        Ok((made, from)) => {
            let start = beat_of(p, at, from).max(0.0);
            let end = p.tempo_map().advance(start, made.duration_secs());
            let bar = p.beats_to_bar(start);
            let len = (p.beats_to_bar(end) - bar) as f32;
            let region = &mut p.tracks[at.0].regions[at.1];
            (region.start_bar, region.len_bars) = (bar as f32 + 1.0, len);
            region.extra.anchor = None;
            if let Some(a) = region.audio.as_mut() {
                (a.start_frame, a.len_frames) = (0, None);
            }
            replace(p, at, made);
            s.audio_editor.selection = None;
        }
        Err(why) => s.status = Some(why.into()),
    }
}

/// Save Selection As: a file of what is chosen, listed in Project Audio.
pub(crate) fn save_selection(p: &mut Project, s: &mut UiState, at: At) {
    match write_part(p, s, at) {
        Ok((made, _)) => {
            let name = made.path.file_name().unwrap_or_default().to_string_lossy();
            s.status = Some(trf("Saved {}", &[&name]));
            p.extras.audio_pool.entry(&made.path);
        }
        Err(why) => s.status = Some(why.into()),
    }
}

/// Create New Region: a region of what is chosen on the same track.
pub(crate) fn new_region(p: &mut Project, s: &mut UiState, (t, r): At) {
    let Some((from, to)) = chosen(p, s, (t, r)) else {
        return;
    };
    if to - from < 0.02 {
        s.status = Some(tr("Nothing is selected").into());
        return;
    }
    let mut copy = p.tracks[t].regions[r].clone();
    copy.extra = Default::default();
    p.tracks[t].regions.push(copy);
    let new = p.tracks[t].regions.len() - 1;
    crate::audio_editor_wave::trim(p, (t, new), from, to);
    s.tracks.select_only(t, new);
}

/// Create Backup: remembers the file and the part the region plays now.
pub(crate) fn backup(p: &mut Project, s: &mut UiState, (t, r): At) {
    let Some(a) = audio_of(p, t, r) else {
        return;
    };
    let backup = AudioBackup {
        path: a.file.path.clone(),
        start_frame: a.start_frame,
        len_frames: a.len_frames,
    };
    p.tracks[t].regions[r].extra.backup = Some(backup);
    s.status = Some(tr("Backup made").into());
}

/// Revert to Backup: plays the backed up file and part again.
pub(crate) fn revert(p: &mut Project, s: &mut UiState, (t, r): At) {
    let Some(backup) = p.tracks[t].regions[r].extra.backup.clone() else {
        s.status = Some(tr("There is no backup of this region").into());
        return;
    };
    let Ok(file) = AudioFile::open(&backup.path) else {
        s.status = Some(tr("The backup file could not be read").into());
        return;
    };
    let frames = file.frames;
    replace(p, (t, r), file);
    let sr_start = backup.start_frame.min(frames);
    if let Some(a) = p.tracks[t].regions[r].audio.as_mut() {
        a.start_frame = sr_start;
        a.len_frames = backup.len_frames.map(|n| n.min(frames - sr_start));
    }
    s.audio_editor.selection = None;
}

/// Search Peak: selects a moment around the loudest sample and puts the playhead there.
pub(crate) fn search_peak(p: &mut Project, s: &mut UiState, at: At) {
    match read(p, at) {
        Ok((file, pcm)) => {
            let loudest = pcm.iter().enumerate().fold((0, 0.0f32), |best, (i, x)| {
                if x.abs() > best.1 {
                    (i / 2, x.abs())
                } else {
                    best
                }
            });
            let secs = loudest.0 as f64 / f64::from(file.sample_rate.max(1));
            select(p, s, at, secs, secs + 0.01);
            p.position_beats = beat_of(p, at, secs).max(0.0);
        }
        Err(why) => s.status = Some(why.into()),
    }
}

/// The first stretch of at least `min` silent frames at or after `from`.
pub(crate) fn silence_after(stereo: &[f32], from: usize, min: usize) -> Option<Range<usize>> {
    let (frames, _) = stereo.as_chunks::<2>();
    let quiet = |f: &[f32; 2]| f[0].abs() < SILENCE && f[1].abs() < SILENCE;
    let mut start = None;
    for (i, frame) in frames.iter().enumerate().skip(from) {
        match (quiet(frame), start) {
            (true, None) => start = Some(i),
            (false, Some(begin)) => {
                if i - begin >= min {
                    return Some(begin..i);
                }
                start = None;
            }
            _ => {}
        }
    }
    start
        .filter(|&b| frames.len() - b >= min)
        .map(|b| b..frames.len())
}

/// Search Silence: selects the next silent stretch after the selection, from the start again
/// after the last one.
pub(crate) fn search_silence(p: &mut Project, s: &mut UiState, at: At) {
    let after = audio_of(p, at.0, at.1)
        .and_then(|a| s.audio_editor.selection_of(a))
        .map_or(0.0, |x| x.1);
    match read(p, at) {
        Ok((file, pcm)) => {
            let sr = f64::from(file.sample_rate.max(1));
            let min = (sr * 0.05) as usize;
            let from = (after * sr).round() as usize;
            match silence_after(&pcm, from, min).or_else(|| silence_after(&pcm, 0, min)) {
                Some(found) => {
                    select(p, s, at, found.start as f64 / sr, found.end as f64 / sr);
                }
                None => s.status = Some(tr("No silence found").into()),
            }
        }
        Err(why) => s.status = Some(why.into()),
    }
}

#[cfg(test)]
#[path = "file_ops_tests.rs"]
mod tests;
