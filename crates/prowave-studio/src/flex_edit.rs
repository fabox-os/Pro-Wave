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
use crate::groove::Template;
use crate::i18n::tr;
pub use crate::model::Project;
use crate::scales::Scale;
use crate::ViewState;
pub use prowave_document::flex_edit::*;
use prowave_engine::AudioFile;
use prowave_engine::PitchShift;
use prowave_engine::TempoMap;
use prowave_engine::WarpPoint;
use std::path::PathBuf;
use std::sync::mpsc::channel;
use std::sync::mpsc::Receiver;

use crate::i18n::trf;
use crate::model::Note;
use crate::model::Region;
use crate::model::Track;
pub use crate::model::TrackKind;
use crate::waker::Waker;
use std::sync::mpsc::TryRecvError;

mod commands;
pub use commands::start;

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
pub enum Outcome {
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

pub struct Task {
    pub track: usize,
    pub region: usize,
    /// The recording it was started for, to check it is still the same region.
    pub path: PathBuf,
    pub command: Command,
    pub result: Receiver<Result<Outcome, String>>,
}

pub struct Render {
    pub fingerprint: u64,
    pub result: Receiver<Result<AudioFile, String>>,
}

/// The Flex work running in the background.
#[derive(Default)]
pub struct FlexState {
    pub tasks: Vec<Task>,
    pub renders: Vec<Render>,
    /// Regions whose edits are to be removed (it needs the context, which the menus lack).
    pub removals: Vec<(usize, usize)>,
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

/// Applies the commands that finished and the sounds that are ready, and starts making the
/// sound of edits that changed. Call once per frame.
pub fn poll(waker: &Waker, pointer_down: bool, p: &mut Project, s: &mut ViewState) {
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

fn poll_tasks(p: &mut Project, s: &mut ViewState) {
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
            // With nothing selected an editor shows the first region of the track, and would
            // ask again for ever if its notes were dropped.
            if s.tracks.selected.is_none_or(|at| at == (t, r)) {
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
pub fn clean_cache(dir: &std::path::Path, days: u64) {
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

fn start_renders(p: &mut Project, s: &mut ViewState) {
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

fn poll_renders(waker: &Waker, p: &mut Project, s: &mut ViewState) {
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

/// Sound files the tests of this crate and of the interface read.
#[cfg(any(test, feature = "test-support"))]
pub mod tests {
    /// A stereo 16-bit WAV with a click at each of `times` (seconds).
    pub fn write_clicks(path: &std::path::Path, times: &[f64], seconds: f64) {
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
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod flow_tests;
