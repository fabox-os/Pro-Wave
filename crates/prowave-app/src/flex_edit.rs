//! Flex Time and Flex Pitch on audio regions (Logic: the Flex mode of a track, Quantize of
//! audio, Flex Pitch's Pitch Correction and "Create MIDI Track from Flex Pitch Data").
//!
//! An edit is kept as data on the region ([`FlexEdit`]): the mode, the Flex markers (a moment
//! of the recording and where it now plays) and the pitch moves. The sound the region plays
//! is made from it in the background (`prowave_engine::warp` and `shift_pitch`) and written to
//! a file in the temporary folder; until it is ready the region plays what it played before.
//! The recording itself is never changed, and the edit is saved with the project and made
//! again when the project opens.
//!
//! The commands that need to know the recording (where the hits are, which notes are sung)
//! read it on a thread too and apply their result when it comes back, if the region is still
//! there.
pub(crate) use prowave_document::flex_edit::*;
use crate::groove::Template;
use crate::i18n::{tr, trf};
use crate::model::{Note, Project, Region, Track, TrackKind};
use crate::{scales::Scale, waker::Waker, UiState};
use prowave_engine::{AudioFile, PitchShift, TempoMap, WarpPoint};
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, TryRecvError};

/// What a command does once the recording has been read.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Command {
    /// Flex markers on the hits, moved to the nearest step of `grid` beats.
    Quantize { grid: f64 },
    /// Flex markers on the beats, moved to the project's beats: the region follows the
    /// project's tempo (Smart Tempo: Adapt Region Tempo).
    FollowProjectTempo,
    /// Flex Pitch: every note moved to the nearest note of the project's key.
    CorrectPitch,
    /// A new software instrument track with the notes Flex Pitch hears.
    MidiFromPitch,
    /// The notes Flex Pitch hears, kept for the note editor (Crest) to show.
    FindNotes,
    /// Every note moved towards the nearest note of a scale, by `amount` percent.
    ScalePitch { root: u8, scale: Scale, amount: u8 },
    /// Flex markers on the hits, moved where a groove puts them: the Groove Track's (`None`)
    /// or a saved one of the project.
    QuantizeGroove(Option<usize>),
    /// The same for a track that follows the Groove Track, marked with what it was made for.
    FollowGroove(u64),
    /// The hits of the region, saved as a groove of the project.
    MakeGroove,
}

/// What the background work found.
enum Outcome {
    Markers {
        markers: Vec<WarpPoint>,
        /// The length of the result, in seconds.
        length: f64,
    },
    Pitch(Vec<PitchShift>),
    Notes(Vec<prowave_engine::DetectedNote>),
    /// The notes of the recording as the note editor shows them.
    Heard(Vec<prowave_engine::DetectedNote>),
    /// Where the region plays its hits, in beats of the song.
    Hits(Vec<f64>),
}

struct Task {
    track: usize,
    region: usize,
    /// The recording it was started for, to check it is still the same region.
    path: PathBuf,
    command: Command,
    result: Receiver<Result<Outcome, String>>,
}

struct Render {
    fingerprint: u64,
    result: Receiver<Result<AudioFile, String>>,
}

/// The Flex work running in the background.
#[derive(Default)]
pub struct FlexState {
    tasks: Vec<Task>,
    renders: Vec<Render>,
    /// Regions whose edits are to be removed (it needs the context, which the menus lack).
    removals: Vec<(usize, usize)>,
    /// A Flex marker is being dragged with the pointer: the sound is made once it is let go,
    /// not for every position on the way there.
    pub marker_dragging: bool,
    /// The same for a marker or a slider of the Audio Track Editor.
    pub editor_dragging: bool,
}

impl FlexState {
    /// Whether anything is still being worked on.
    pub fn busy(&self) -> bool {
        !self.tasks.is_empty() || !self.renders.is_empty() || !self.removals.is_empty()
    }

    /// Removes the Flex edits of region `r` of track `t` on the next [`poll`].
    pub fn remove_later(&mut self, t: usize, r: usize) {
        self.removals.push((t, r));
    }
}

/// Starts a command on region `r` of track `t`.
pub fn start(p: &Project, s: &mut UiState, t: usize, r: usize, command: Command) {
    let Some(a) = audio_of(p, t, r) else {
        s.status = Some(tr("Flex: this region has no recorded audio").into());
        return;
    };
    if s.flex.tasks.iter().any(|j| {
        (j.track, j.region, j.command) == (t, r, command)
            && (command != Command::FindNotes || j.path == recording_path(a))
    }) {
        return;
    }
    let file = recording_of(a).clone();
    let edit = if command == Command::FindNotes {
        None
    } else {
        a.flex.clone()
    };
    let path = file.path.clone();
    let map = p.tempo_map();
    let origin = file_origin(p, t, r);
    let fifths = crate::score::fifths(p.key);
    let groove = match command {
        Command::QuantizeGroove(Some(i)) => p.groove_templates.get(i).map(|g| g.template.clone()),
        Command::QuantizeGroove(None) | Command::FollowGroove(_) => crate::groove::template(p),
        _ => None,
    };
    if matches!(
        command,
        Command::QuantizeGroove(_) | Command::FollowGroove(_)
    ) && groove.is_none()
    {
        s.status = Some(tr("Flex: there is no groove to quantize to").into());
        return;
    }
    let (tx, result) = channel();
    let spawned = std::thread::Builder::new()
        .name("prowave-flex".into())
        .spawn(move || {
            let found = work(&file, edit.as_ref(), &map, origin, fifths, groove, command);
            let _ = tx.send(found);
        });
    match spawned {
        Ok(_) => {
            s.flex.tasks.push(Task {
                track: t,
                region: r,
                path,
                command,
                result,
            });
            if command != Command::FindNotes {
                s.status = Some(tr("Flex: analysing…").into());
            }
        }
        Err(e) => {
            let message = format!("cannot start the Flex analysis: {e}");
            if command == Command::FindNotes {
                s.crest.set_notes(t, r, path, Err(message));
            } else {
                s.status = Some(message);
            }
        }
    }
}

fn work(
    file: &AudioFile,
    edit: Option<&FlexEdit>,
    map: &TempoMap,
    origin: f64,
    fifths: i8,
    groove: Option<Template>,
    command: Command,
) -> Result<Outcome, String> {
    let found = file.analyze().map_err(|e| e.to_string())?;
    let place = |src: f64| edit.map_or(src, |e| e.place_of(src));
    let hits = match edit {
        Some(e) => e
            .transients
            .clone()
            .unwrap_or_else(|| prowave_engine::transients(&found.strength, e.sensitivity)),
        None => found.onsets.clone(),
    };
    match command {
        Command::QuantizeGroove(_) | Command::FollowGroove(_) => {
            let Some(groove) = groove else {
                return Err(tr("Flex: there is no groove to quantize to").into());
            };
            let s0 = map.seconds_at(origin);
            let markers = markers_from(hits.iter().map(|t| {
                let beat = groove.quantize(map.beat_at(s0 + t));
                (*t, map.seconds_at(beat.max(origin)) - s0)
            }));
            if markers.is_empty() && matches!(command, Command::QuantizeGroove(_)) {
                return Err(tr("no hits found to quantize").into());
            }
            let length = length_of(&markers, file.duration_secs());
            Ok(Outcome::Markers { markers, length })
        }
        Command::MakeGroove => {
            let s0 = map.seconds_at(origin);
            Ok(Outcome::Hits(
                hits.iter().map(|t| map.beat_at(s0 + place(*t))).collect(),
            ))
        }
        Command::Quantize { grid } => {
            let grid = if grid.is_finite() && grid > 0.0 {
                grid
            } else {
                0.25
            };
            let s0 = map.seconds_at(origin);
            let markers = markers_from(hits.iter().map(|t| {
                let beat = map.beat_at(s0 + t) - origin;
                let q = (beat / grid).round() * grid;
                (*t, map.seconds_at(origin + q.max(0.0)) - s0)
            }));
            let length = length_of(&markers, file.duration_secs());
            if markers.is_empty() {
                return Err(tr("no hits found to quantize").into());
            }
            Ok(Outcome::Markers { markers, length })
        }
        Command::FollowProjectTempo => {
            if found.beats.len() < 2 {
                return Err(tr("no steady beat found").into());
            }
            let (markers, length) = follow_tempo(&found.beats, file.duration_secs(), map, origin);
            Ok(Outcome::Markers { markers, length })
        }
        Command::CorrectPitch
        | Command::ScalePitch { .. }
        | Command::MidiFromPitch
        | Command::FindNotes => {
            let stereo = file.read_stereo().map_err(|e| e.to_string())?;
            let mono: Vec<f32> = stereo.chunks(2).map(|c| (c[0] + c[1]) * 0.5).collect();
            let notes = prowave_engine::detect_notes(&mono, file.sample_rate, &found.onsets);
            if command == Command::FindNotes {
                return Ok(Outcome::Heard(notes));
            }
            if notes.is_empty() {
                return Err(tr("no notes with a clear pitch found").into());
            }
            // Into the time of the result (after any Flex Time markers).
            let notes: Vec<_> = notes
                .into_iter()
                .map(|n| prowave_engine::DetectedNote {
                    start: place(n.start),
                    end: place(n.end),
                    ..n
                })
                .collect();
            if command == Command::MidiFromPitch {
                return Ok(Outcome::Notes(notes));
            }
            Ok(Outcome::Pitch(
                notes
                    .iter()
                    .filter_map(|n| {
                        let semitones = match command {
                            Command::ScalePitch {
                                root,
                                scale,
                                amount,
                            } => {
                                (scale.nearest(root, n.pitch) - n.pitch)
                                    * f32::from(amount.min(100))
                                    / 100.0
                            }
                            _ => nearest_in_key(n.pitch, fifths) - n.pitch,
                        };
                        (semitones.abs() > 0.05).then_some(PitchShift {
                            start: n.start,
                            end: n.end,
                            semitones,
                        })
                    })
                    .collect(),
            ))
        }
    }
}

/// The length of the sound `markers` make from a recording of `duration` seconds.
fn length_of(markers: &[WarpPoint], duration: f64) -> f64 {
    match markers.last() {
        Some(m) => m.dst + (duration - m.src).max(0.0),
        None => duration,
    }
}

/// Applies the commands that finished and the sounds that are ready, and starts making the
/// sound of edits that changed. Call once per frame.
pub fn poll(waker: &Waker, pointer_down: bool, p: &mut Project, s: &mut UiState) {
    // A drag that ended without the marker seeing its release (the region was deleted under
    // the pointer, say) must not keep the sound from being made.
    if s.flex.marker_dragging && !pointer_down {
        s.flex.marker_dragging = false;
    }
    for (t, r) in std::mem::take(&mut s.flex.removals) {
        remove(p, t, r, waker);
    }
    poll_tasks(p, s);
    start_renders(p, s);
    poll_renders(waker, p, s);
    if s.flex.busy() {
        waker.wake_after(std::time::Duration::from_millis(100));
    }
}

fn poll_tasks(p: &mut Project, s: &mut UiState) {
    if s.flex.tasks.is_empty() {
        return;
    }
    let mut finished = Vec::new();
    s.flex.tasks.retain(|job| {
        let result = match job.result.try_recv() {
            Err(TryRecvError::Empty) => return true,
            Err(e @ TryRecvError::Disconnected) if job.command == Command::FindNotes => {
                Err(e.to_string())
            }
            Err(TryRecvError::Disconnected) => return false,
            Ok(result) => result,
        };
        finished.push((job.track, job.region, job.path.clone(), job.command, result));
        false
    });
    for (t, r, path, command, result) in finished {
        let same = audio_of(p, t, r).is_some_and(|a| recording_path(a) == path);
        if !same {
            continue;
        }
        if command == Command::FindNotes {
            if s.tracks.selected == Some((t, r)) {
                match result {
                    Ok(Outcome::Heard(notes)) => s.crest.set_notes(t, r, path, Ok(notes)),
                    Err(e) => s.crest.set_notes(t, r, path, Err(e)),
                    _ => {}
                }
            }
            continue;
        }
        let outcome = match result {
            Ok(o) => o,
            Err(e) => {
                s.status = Some(trf("Flex: {}", &[&e]));
                continue;
            }
        };
        if !matches!(command, Command::FollowGroove(_)) {
            s.status = None;
        }
        match outcome {
            Outcome::Markers { markers, length } => {
                let mode = flex_mode_of(p, t, r);
                set_mode(p, t, r, mode);
                if let Some(f) = p.tracks[t].regions[r]
                    .audio
                    .as_mut()
                    .and_then(|a| a.flex.as_mut())
                {
                    f.markers = markers;
                    f.groove = match command {
                        Command::FollowGroove(key) => Some(key),
                        _ => None,
                    };
                }
                cover(p, t, r, length);
                if !matches!(command, Command::FollowGroove(_)) {
                    s.status = Some(tr("Flex: markers set").into());
                }
            }
            Outcome::Pitch(shifts) => {
                let mode = flex_mode_of(p, t, r);
                set_mode(p, t, r, mode);
                let n = shifts.len();
                if let Some(f) = p.tracks[t].regions[r]
                    .audio
                    .as_mut()
                    .and_then(|a| a.flex.as_mut())
                {
                    f.pitch = shifts;
                }
                s.status = Some(trf("Flex Pitch: {} notes corrected", &[&n]));
            }
            Outcome::Notes(notes) => {
                let made = midi_track_from(p, t, r, &notes);
                s.status = Some(trf("Flex Pitch: {} notes on a new track", &[&made]));
            }
            Outcome::Heard(_) => continue,
            Outcome::Hits(hits) => {
                let name = p.tracks[t].regions[r].name.clone();
                match crate::groove::template_of(&hits, p.bar_len(0)) {
                    Some(template) => {
                        s.status = Some(trf("Groove template saved: {}", &[&name]));
                        p.groove_templates
                            .push(crate::groove::Saved { name, template });
                    }
                    None => s.status = Some(tr("no hits found to quantize").into()),
                }
            }
        }
        p.song_rev += 1;
    }
}

/// Adds a software instrument track under track `t` with a region at the place of region `r`
/// holding `notes`. Returns how many notes it has.
fn midi_track_from(
    p: &mut Project,
    t: usize,
    r: usize,
    notes: &[prowave_engine::DetectedNote],
) -> usize {
    let src = &p.tracks[t].regions[r];
    let origin = p.region_start_beats(src);
    let map = p.tempo_map();
    let s0 = map.seconds_at(origin);
    let beats = |sec: f64| (map.beat_at(s0 + sec) - origin) as f32;
    let midi: Vec<Note> = notes
        .iter()
        .map(|n| {
            let start = beats(n.start).max(0.0);
            Note {
                start,
                len: (beats(n.end) - start).max(1.0 / 32.0),
                pitch: n.pitch.round().clamp(0.0, 127.0) as u8,
                vel: (40.0 + 87.0 * n.level.clamp(0.0, 1.0)).round() as u8,
                ..Default::default()
            }
        })
        .collect();
    let region = Region {
        name: format!("{} (Flex Pitch)", src.name),
        start_bar: src.start_bar,
        len_bars: src.len_bars,
        notes: midi,
        controls: Vec::new(),
        folder: None,
        audio: None,
        params: crate::model::RegionParams::default(),
        generated: None,
        aria: None,
        ..Default::default()
    };
    let mut track = Track::new(
        format!("{} (Flex Pitch)", p.tracks[t].name),
        TrackKind::Instrument,
    );
    let made = region.notes.len();
    track.regions.push(region);
    p.tracks.insert(t + 1, track);
    made
}

/// The folder the sounds of Flex edits are written to: the user's own config folder (a shared
/// temporary folder could be prepared by another user), the temporary one only when there is
/// none.
fn cache_dir() -> PathBuf {
    crate::recent_files::config_dir()
        .map(|d| d.join("flex-cache"))
        .unwrap_or_else(|| {
            crate::host::temp_dir().join(format!("prowave-flex-{}", crate::host::process_id()))
        })
}

/// How long a made sound is kept after it was last made, in days.
const CACHE_DAYS: u64 = 14;
/// Renders running at once: each reads a whole recording.
const MAX_RENDERS: usize = 4;

/// Removes sounds nobody asked for in a while (once per run), so the folder does not grow
/// without end.
pub(crate) fn clean_cache(dir: &std::path::Path, days: u64) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let limit = std::time::Duration::from_secs(days * 86_400);
    for e in entries.flatten() {
        let old = e
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.elapsed().ok())
            .is_some_and(|age| age > limit);
        let ours = e
            .path()
            .extension()
            .is_some_and(|x| x == "wav" || x == "part");
        if old && ours {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

fn start_renders(p: &mut Project, s: &mut UiState) {
    // Wait for marker or note edits to settle before rendering the sound.
    if s.flex.marker_dragging || s.flex.editor_dragging || s.crest.dragging() {
        return;
    }
    static CLEANED: std::sync::Once = std::sync::Once::new();
    for track in &mut p.tracks {
        for region in &mut track.regions {
            let Some(a) = region.audio.as_mut() else {
                continue;
            };
            let Some(f) = a.flex.as_mut() else { continue };
            f.follow_markers();
            let fp = f.fingerprint();
            if f.rendered == fp || s.flex.renders.iter().any(|r| r.fingerprint == fp) {
                continue;
            }
            if f.is_neutral() {
                // Nothing moved: the recording itself plays.
                if a.file.path != f.original.path {
                    a.file = f.original.clone();
                    p.song_rev += 1;
                }
                if let Some(f) = a.flex.as_mut() {
                    f.rendered = fp;
                }
                continue;
            }
            if s.flex.renders.len() >= MAX_RENDERS {
                // The rest wait their turn (this runs every frame).
                return;
            }
            CLEANED.call_once(|| clean_cache(&cache_dir(), CACHE_DAYS));
            let edit = f.clone();
            let (tx, result) = channel();
            let spawned = std::thread::Builder::new()
                .name("prowave-flex-render".into())
                .spawn(move || {
                    let _ = tx.send(render(&edit, fp));
                });
            if spawned.is_ok() {
                s.flex.renders.push(Render {
                    fingerprint: fp,
                    result,
                });
            }
        }
    }
}

/// Makes the sound of an edit (or finds it already made).
fn render(edit: &FlexEdit, fingerprint: u64) -> Result<AudioFile, String> {
    let dir = cache_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = dir.join(format!("{fingerprint:016x}.wav"));
    if let Ok(f) = AudioFile::open(&path) {
        return Ok(f);
    }
    let sr = edit.original.sample_rate;
    let input = edit.original.read_stereo().map_err(|e| e.to_string())?;
    let timed = if edit.markers.is_empty() && !edit.params.changes_sound(edit.mode) {
        input
    } else {
        let hits = match &edit.transients {
            _ if !prowave_engine::uses_transients(edit.mode, edit.params) => Vec::new(),
            Some(hits) => hits.clone(),
            None => {
                let found = edit.original.analyze().map_err(|e| e.to_string())?;
                prowave_engine::transients(&found.strength, edit.sensitivity)
            }
        };
        prowave_engine::warp_with(&input, sr, &edit.markers, &hits, edit.mode, edit.params)
    };
    let pitched = if edit.pitch.is_empty() && edit.shapes.is_empty() {
        timed
    } else {
        // Pitch moves keep the time; every mode moves pitch the same way.
        prowave_engine::render_pitch(&timed, sr, &edit.pitch, &edit.shapes, edit.keep_formants)
    };
    prowave_engine::write_wav(&path, &pitched, sr).map_err(|e| e.to_string())?;
    AudioFile::open(&path).map_err(|e| e.to_string())
}

fn poll_renders(waker: &Waker, p: &mut Project, s: &mut UiState) {
    let mut done = Vec::new();
    s.flex.renders.retain(|job| match job.result.try_recv() {
        Err(TryRecvError::Empty) => true,
        Err(TryRecvError::Disconnected) => false,
        Ok(result) => {
            done.push((job.fingerprint, result));
            false
        }
    });
    for (fp, result) in done {
        let file = match result {
            Ok(f) => f,
            Err(e) => {
                s.status = Some(trf("Flex: cannot make the sound: {}", &[&e]));
                continue;
            }
        };
        for track in &mut p.tracks {
            for region in &mut track.regions {
                let Some(a) = region.audio.as_mut() else {
                    continue;
                };
                // Only the region whose edit was rendered takes the sound; an edit changed since
                // then stays as it is (taking it first would drop its pitch and markers).
                if !a.flex.as_ref().is_some_and(|f| f.fingerprint() == fp) {
                    continue;
                }
                let Some(mut f) = a.flex.take() else {
                    continue;
                };
                f.rendered = fp;
                // A trimmed region keeps playing the same part of the new sound.
                let (start_frame, len_frames) = (a.start_frame, a.len_frames);
                *a = crate::import::audio_region(file.clone(), waker);
                a.start_frame = start_frame;
                a.len_frames = len_frames;
                a.flex = Some(f);
                p.song_rev += 1;
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use prowave_engine::FlexMode;

    /// A stereo 16-bit WAV with a click at each of `times` (seconds).
    pub(crate) fn write_clicks(path: &std::path::Path, times: &[f64], seconds: f64) {
        const RATE: u32 = 44_100;
        let frames = (seconds * f64::from(RATE)) as usize;
        let mut v = vec![0i16; frames];
        for t in times {
            let a = (t * f64::from(RATE)) as usize;
            for k in 0..300 {
                if a + k < frames {
                    v[a + k] = if k % 2 == 0 { 20_000 } else { -20_000 };
                }
            }
        }
        let data_len = (frames * 4) as u32;
        let mut b = Vec::new();
        b.extend_from_slice(b"RIFF");
        b.extend_from_slice(&(36 + data_len).to_le_bytes());
        b.extend_from_slice(b"WAVEfmt ");
        b.extend_from_slice(&16u32.to_le_bytes());
        b.extend_from_slice(&1u16.to_le_bytes());
        b.extend_from_slice(&2u16.to_le_bytes());
        b.extend_from_slice(&RATE.to_le_bytes());
        b.extend_from_slice(&(RATE * 4).to_le_bytes());
        b.extend_from_slice(&4u16.to_le_bytes());
        b.extend_from_slice(&16u16.to_le_bytes());
        b.extend_from_slice(b"data");
        b.extend_from_slice(&data_len.to_le_bytes());
        for s in v {
            b.extend_from_slice(&s.to_le_bytes());
            b.extend_from_slice(&s.to_le_bytes());
        }
        std::fs::write(path, b).unwrap();
    }

    /// A stereo 16-bit WAV of sine notes: (start, end, MIDI pitch).
    pub(crate) fn write_notes(path: &std::path::Path, notes: &[(f64, f64, f32)], seconds: f64) {
        const RATE: u32 = 44_100;
        let frames = (seconds * f64::from(RATE)) as usize;
        let mut v = vec![0i16; frames];
        for (a, b, m) in notes {
            let hz = 440.0 * 2f64.powf((f64::from(*m) - 69.0) / 12.0);
            let (from, to) = (
                (a * f64::from(RATE)) as usize,
                ((b * f64::from(RATE)) as usize).min(frames),
            );
            for (i, s) in v.iter_mut().enumerate().take(to).skip(from) {
                let t = i as f64 / f64::from(RATE);
                *s = ((std::f64::consts::TAU * hz * t).sin() * 12_000.0) as i16;
            }
        }
        let data_len = (frames * 4) as u32;
        let mut b = Vec::new();
        b.extend_from_slice(b"RIFF");
        b.extend_from_slice(&(36 + data_len).to_le_bytes());
        b.extend_from_slice(b"WAVEfmt ");
        b.extend_from_slice(&16u32.to_le_bytes());
        b.extend_from_slice(&1u16.to_le_bytes());
        b.extend_from_slice(&2u16.to_le_bytes());
        b.extend_from_slice(&RATE.to_le_bytes());
        b.extend_from_slice(&(RATE * 4).to_le_bytes());
        b.extend_from_slice(&4u16.to_le_bytes());
        b.extend_from_slice(&16u16.to_le_bytes());
        b.extend_from_slice(b"data");
        b.extend_from_slice(&data_len.to_le_bytes());
        for s in v {
            b.extend_from_slice(&s.to_le_bytes());
            b.extend_from_slice(&s.to_le_bytes());
        }
        std::fs::write(path, b).unwrap();
    }

    fn project_with(path: &std::path::Path) -> (Project, usize) {
        let mut p = Project::empty();
        p.tempo = 120.0;
        crate::import::import_audio(&mut p, path, &Waker::default()).unwrap();
        // The region at bar 1, so seconds and beats are easy: half a second a beat.
        let t = p.tracks.len() - 1;
        p.tracks[t].regions[0].start_bar = 1.0;
        (p, t)
    }

    /// Polls until nothing is running.
    fn settle(p: &mut Project, s: &mut UiState) {
        let waker = Waker::default();
        let began = web_time::Instant::now();
        loop {
            poll(&waker, false, p, s);
            if !s.flex.busy() {
                break;
            }
            assert!(began.elapsed().as_secs() < 60, "Flex never finished");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }

    #[test]
    fn old_sounds_are_cleaned_and_other_files_left_alone() {
        let dir = tempfile::tempdir().unwrap();
        for name in ["a.wav", "b.wav.part", "notes.txt"] {
            std::fs::write(dir.path().join(name), b"x").unwrap();
        }
        clean_cache(dir.path(), 14);
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 3, "all new");
        // With a limit of zero days everything of ours is old.
        std::thread::sleep(std::time::Duration::from_millis(20));
        clean_cache(dir.path(), 0);
        let left: Vec<String> = std::fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(left, ["notes.txt"]);
        assert!(clean_cache_missing());
    }

    fn clean_cache_missing() -> bool {
        clean_cache(std::path::Path::new("/no/such/folder"), 1);
        true
    }

    #[test]
    fn a_replaced_recording_is_another_sound() {
        let dir = tempfile::tempdir().unwrap();
        let wav = dir.path().join("r.wav");
        write_clicks(&wav, &[0.5], 2.0);
        let a = FlexEdit::new(AudioFile::open(&wav).unwrap(), FlexMode::Rhythmic);
        write_clicks(&wav, &[0.5], 3.0);
        let b = FlexEdit::new(AudioFile::open(&wav).unwrap(), FlexMode::Rhythmic);
        assert_ne!(a.fingerprint(), b.fingerprint());
    }

    #[test]
    fn markers_stay_in_order() {
        let m = markers_from([
            (1.0, 1.0),
            (0.5, 2.0),
            (2.0, 0.5),
            (3.0, 3.0),
            (f64::NAN, 4.0),
        ]);
        assert_eq!(
            m.iter().map(|m| (m.src, m.dst)).collect::<Vec<_>>(),
            [(1.0, 1.0), (3.0, 3.0)]
        );
        let edit = FlexEdit {
            markers: m,
            ..FlexEdit::new(
                AudioFile {
                    path: "x.wav".into(),
                    sample_rate: 44_100,
                    frames: 1,
                    channels: 2,
                },
                FlexMode::Rhythmic,
            )
        };
        assert_eq!(edit.place_of(0.5), 0.5);
        assert_eq!(edit.place_of(2.0), 2.0);
        assert_eq!(edit.place_of(4.0), 4.0);
        let mut other = edit.clone();
        other.mode = FlexMode::Slicing;
        assert_ne!(edit.fingerprint(), other.fingerprint());
    }

    #[test]
    fn flex_markers_are_found_dragged_added_and_removed() {
        let mut m = markers_from([(1.0, 1.0), (2.0, 2.0)]);
        // A press takes the marker nearest the pointer, within the tolerance.
        assert_eq!(marker_near(&m, 1.04, 0.05), Some(0));
        assert_eq!(marker_near(&m, 2.0, 0.05), Some(1));
        assert_eq!(marker_near(&m, 1.5, 0.05), None);

        // A dragged marker keeps its neighbours' order, and its moment in the recording.
        move_marker(&mut m, 0, 5.0);
        assert!(
            (m[0].dst - 1.998).abs() < 1e-9,
            "stopped before the next one"
        );
        assert_eq!(m[0].src, 1.0);
        move_marker(&mut m, 0, -1.0);
        assert_eq!(m[0].dst, 0.0, "not before the start");
        move_marker(&mut m, 1, f64::NAN);
        assert!((m[1].dst - 2.0).abs() < 1e-9, "a bad value changes nothing");

        // A marker added between two keeps the order; one on top of another is refused.
        let at = add_marker(&mut m, 1.5, 1.5).expect("between the two");
        assert_eq!(at, 1);
        assert!(add_marker(&mut m, 1.5, 1.5).is_none());
        assert!(add_marker(&mut m, f64::NAN, 1.0).is_none());
        assert!(remove_marker(&mut m, at));
        assert_eq!(m.len(), 2);
        assert!(!remove_marker(&mut m, 9));

        // source_at is place_of backwards.
        let edit = FlexEdit {
            markers: markers_from([(1.0, 0.5), (2.0, 2.5)]),
            ..FlexEdit::new(
                AudioFile {
                    path: "x.wav".into(),
                    sample_rate: 44_100,
                    frames: 1,
                    channels: 2,
                },
                FlexMode::Rhythmic,
            )
        };
        for src in [0.25, 0.9, 1.0, 1.4, 2.0, 3.0] {
            let dst = edit.place_of(src);
            assert!(
                (source_at(&edit.markers, dst) - src).abs() < 1e-9,
                "src {src} at {dst}"
            );
        }
    }

    #[test]
    fn the_result_is_as_long_as_the_markers_say() {
        let file = AudioFile {
            path: "x.wav".into(),
            sample_rate: 44_100,
            frames: 88_200,
            channels: 2,
        };
        let mut edit = FlexEdit::new(file, FlexMode::Rhythmic);
        assert_eq!(edit.length(), 2.0, "no markers: the recording's length");
        edit.markers = markers_from([(0.5, 1.0), (1.5, 3.0)]);
        // The last marker plays at 3.0 s; the half second of recording after it follows.
        assert!((edit.length() - 3.5).abs() < 1e-9, "{}", edit.length());
    }

    #[test]
    fn the_key_decides_where_a_note_goes() {
        assert_eq!(nearest_in_key(60.3, 0), 60.0);
        assert_eq!(nearest_in_key(61.2, 0), 62.0, "C# is not in C major");
        assert_eq!(nearest_in_key(66.0, 1), 66.0, "F# is in G major");
        assert_eq!(nearest_in_key(65.8, 1), 66.0);
        assert_eq!(nearest_in_key(70.0, -1), 70.0, "Bb is in F major");
    }

    #[test]
    fn quantize_moves_the_hits_to_the_grid_and_the_region_plays_the_result() {
        let dir = tempfile::tempdir().unwrap();
        let wav = dir.path().join("drums.wav");
        // At 120 BPM the beats are half a second apart: two hits are late, one early.
        write_clicks(&wav, &[0.5, 1.04, 1.47, 2.0, 2.53], 3.5);
        let (mut p, t) = project_with(&wav);
        let original = p.tracks[t].regions[0]
            .audio
            .as_ref()
            .unwrap()
            .file
            .path
            .clone();
        let mut s = UiState::new();
        set_mode(&mut p, t, 0, FlexMode::Slicing);
        start(&p, &mut s, t, 0, Command::Quantize { grid: 1.0 });
        settle(&mut p, &mut s);
        let a = p.tracks[t].regions[0].audio.as_ref().unwrap();
        let f = a.flex.as_ref().unwrap();
        assert_eq!(f.mode, FlexMode::Slicing);
        assert!(f.markers.len() >= 4, "{:?}", f.markers);
        for m in &f.markers {
            assert!(
                ((m.dst * 2.0) - (m.dst * 2.0).round()).abs() < 0.01,
                "{m:?}"
            );
        }
        // The region now plays a new file; the recording is untouched.
        assert_ne!(a.file.path, original);
        assert_eq!(f.original.path, original);
        assert_eq!(f.rendered, f.fingerprint());
        let found = a.file.analyze().unwrap();
        for o in &found.onsets {
            let off = (o * 2.0 - (o * 2.0).round()).abs() / 2.0;
            assert!(off < 0.012, "a hit at {o}");
        }
        // Removing the edit plays the recording again.
        remove(&mut p, t, 0, &Waker::default());
        let a = p.tracks[t].regions[0].audio.as_ref().unwrap();
        assert!(a.flex.is_none());
        assert_eq!(a.file.path, original);
    }

    #[test]
    fn pitch_is_corrected_to_the_key_and_made_into_midi() {
        let dir = tempfile::tempdir().unwrap();
        let wav = dir.path().join("vocal.wav");
        // A slightly sharp E (64.3), then a C# (61) that is not in C major.
        write_notes(&wav, &[(0.0, 0.8, 64.3), (1.0, 1.8, 61.0)], 2.0);
        let (mut p, t) = project_with(&wav);
        p.key = "Cmaj";
        let mut s = UiState::new();
        start(&p, &mut s, t, 0, Command::CorrectPitch);
        settle(&mut p, &mut s);
        let f = p.tracks[t].regions[0]
            .audio
            .as_ref()
            .unwrap()
            .flex
            .clone()
            .unwrap();
        assert_eq!(f.pitch.len(), 2, "{:?}", f.pitch);
        assert!((f.pitch[0].semitones + 0.3).abs() < 0.1, "{:?}", f.pitch);
        assert!(
            (f.pitch[1].semitones.abs() - 1.0).abs() < 0.1,
            "C# goes to C or D: {:?}",
            f.pitch
        );
        // The made sound has the new pitches.
        let a = p.tracks[t].regions[0].audio.as_ref().unwrap();
        let stereo = a.file.read_stereo().unwrap();
        let mono: Vec<f32> = stereo.chunks(2).map(|c| (c[0] + c[1]) * 0.5).collect();
        let notes = prowave_engine::detect_notes(&mono, 44_100, &[1.0]);
        assert!((notes[0].pitch - 64.0).abs() < 0.15, "{notes:?}");

        // Create MIDI: a new track under it with the two notes.
        let tracks = p.tracks.len();
        start(&p, &mut s, t, 0, Command::MidiFromPitch);
        settle(&mut p, &mut s);
        assert_eq!(p.tracks.len(), tracks + 1);
        let midi = &p.tracks[t + 1];
        assert_eq!(midi.kind, TrackKind::Instrument);
        let n = &midi.regions[0].notes;
        assert_eq!(n.len(), 2, "{n:?}");
        assert_eq!(n[0].pitch, 64);
        assert!(
            (n[1].start - 2.0).abs() < 0.1,
            "second note on beat 3: {n:?}"
        );
    }

    #[test]
    fn a_region_can_follow_the_project_tempo() {
        let dir = tempfile::tempdir().unwrap();
        let wav = dir.path().join("loop.wav");
        // A loop at 100 BPM in a project at 120.
        let times: Vec<f64> = (0..16).map(|k| 0.3 + k as f64 * 0.6).collect();
        write_clicks(&wav, &times, 10.0);
        let (mut p, t) = project_with(&wav);
        let mut s = UiState::new();
        start(&p, &mut s, t, 0, Command::FollowProjectTempo);
        settle(&mut p, &mut s);
        let a = p.tracks[t].regions[0].audio.as_ref().unwrap();
        let found = a.file.analyze().unwrap();
        let tempo = found.tempo.unwrap();
        assert!((tempo.bpm - 120.0).abs() < 1.5, "{}", tempo.bpm);
        // The region got shorter with the faster tempo.
        assert!(
            p.tracks[t].regions[0].len_bars < 4.6,
            "{}",
            p.tracks[t].regions[0].len_bars
        );
    }

    #[test]
    fn a_region_without_audio_and_a_gone_region_change_nothing() {
        let mut p = Project::demo();
        let mut s = UiState::new();
        start(&p, &mut s, 0, 0, Command::CorrectPitch);
        assert!(!s.flex.busy());
        assert_eq!(
            s.status.as_deref(),
            Some("Flex: this region has no recorded audio")
        );
        let dir = tempfile::tempdir().unwrap();
        let wav = dir.path().join("x.wav");
        write_clicks(&wav, &[0.5, 1.0], 2.0);
        let (mut q, t) = project_with(&wav);
        start(&q, &mut s, t, 0, Command::Quantize { grid: 1.0 });
        q.tracks[t].regions.clear();
        settle(&mut q, &mut s);
        assert!(q.tracks[t].regions.is_empty());
        settle(&mut p, &mut s);
    }
}
