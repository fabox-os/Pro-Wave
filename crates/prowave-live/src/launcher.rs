//! The launcher: what each row plays, and what it is queued to do next.
use std::sync::Arc;

/// The shortest loop, in beats.
const MIN_BEATS: f64 = 1.0 / 64.0;
/// The longest loop, in beats.
const MAX_BEATS: f64 = 4096.0;
/// How late a clip may be activated and still play the notes that are already due.
const LATE_BEATS: f64 = 0.25;
/// The fade at the edges of an audio loop's starts and stops, in frames (about 2 ms).
const FADE: f32 = 96.0;
const EPS: f64 = 1e-9;

/// A note of a MIDI loop; `start` and `len` are in beats from the start of the loop.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Note {
    pub start: f64,
    pub len: f64,
    pub pitch: u8,
    pub vel: u8,
}

/// What a loop holds.
pub enum Content {
    /// Stereo frames that last the whole loop, whatever their rate.
    Audio(Arc<[[f32; 2]]>),
    /// Notes sorted by their start.
    Midi(Arc<[Note]>),
}

/// A loop ready to be played.
pub struct Clip {
    content: Content,
    beats: f64,
    looping: bool,
}

impl Clip {
    /// A loop `beats` long; `looping` false plays it once. Notes outside the loop are left
    /// out. Allocates: make clips off the audio thread.
    pub fn new(content: Content, beats: f64, looping: bool) -> Self {
        let beats = if beats.is_finite() {
            beats.clamp(MIN_BEATS, MAX_BEATS)
        } else {
            4.0
        };
        let content = match content {
            Content::Midi(notes) => {
                let mut inside: Vec<Note> = notes
                    .iter()
                    .filter(|n| n.start >= 0.0 && n.start < beats && n.len > 0.0)
                    .copied()
                    .collect();
                inside.sort_by(|a, b| a.start.total_cmp(&b.start));
                Content::Midi(inside.into())
            }
            audio => audio,
        };
        Self {
            content,
            beats,
            looping,
        }
    }

    pub fn beats(&self) -> f64 {
        self.beats
    }
}

/// What the interface asks of the launcher. `row` is the track.
pub enum Command {
    /// At beat `at`, the row starts `clip` in place of what it plays.
    Launch { row: u16, at: f64, clip: Box<Clip> },
    /// At beat `at`, the row stops.
    Stop { row: u16, at: f64 },
    /// Puts `clip` in place of the row's loop without moving it in time (the tempo changed, or
    /// the loop was edited). With a launch queued, it is the queued loop that changes.
    Swap { row: u16, clip: Box<Clip> },
    /// Stops the row at once and gives it back to the Tracks area.
    Release { row: u16 },
    /// Sets the Remix FX (handled by the [`crate::RemixProcessor`], not the launcher).
    Remix(crate::Remix),
}

/// What the launcher plays at one frame.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Event {
    Audio {
        row: u16,
        left: f32,
        right: f32,
    },
    NoteOn {
        row: u16,
        pitch: u8,
        vel: u8,
        end_beat: f64,
    },
    /// The row changes what it plays: notes still sounding on it must be released.
    Silence {
        row: u16,
    },
}

struct Playing {
    clip: Box<Clip>,
    at: f64,
    /// The start of the pass of the loop the notes are read from.
    pass: f64,
    next_note: usize,
    /// The beat of the last frame played.
    last: f64,
    /// Frames played, for the fade in.
    age: u32,
}

impl Playing {
    fn new(clip: Box<Clip>, at: f64, beat: f64) -> Self {
        let mut p = Self {
            clip,
            at,
            pass: at,
            next_note: 0,
            last: at,
            age: 0,
        };
        if beat - at > LATE_BEATS {
            p.find(beat);
        }
        p
    }

    /// Puts the note reader at `beat` (after a jump of the playhead): notes from there on are
    /// still to play.
    fn find(&mut self, beat: f64) {
        let passes = ((beat - self.at) / self.clip.beats).floor();
        self.pass = self.at + passes * self.clip.beats;
        if let Content::Midi(notes) = &self.clip.content {
            let into = beat - self.pass - EPS;
            self.next_note = notes.partition_point(|n| n.start < into);
        }
    }
}

enum Queued {
    Launch { at: f64, clip: Box<Clip> },
    Stop { at: f64 },
}

impl Queued {
    fn at(&self) -> f64 {
        match self {
            Queued::Launch { at, .. } | Queued::Stop { at } => *at,
        }
    }
}

#[derive(Default)]
struct Row {
    current: Option<Playing>,
    queued: Option<Queued>,
    /// The row's track plays loops, not its regions.
    owned: bool,
    listed: bool,
}

/// Plays the loops of the grid.
pub struct Launcher {
    rows: Vec<Row>,
    /// The rows with something playing or queued.
    active: Vec<u16>,
    /// The boxes travel back whole: taking a clip out of its box would free the box here.
    #[allow(clippy::vec_box)]
    retired: Vec<Box<Clip>>,
}

impl Launcher {
    /// A launcher of `rows` rows. Allocates.
    pub fn new(rows: u16) -> Self {
        Self {
            rows: (0..rows).map(|_| Row::default()).collect(),
            active: Vec::with_capacity(usize::from(rows)),
            retired: Vec::with_capacity(usize::from(rows) * 2 + 16),
        }
    }

    /// Whether the row's track plays its loops instead of its regions.
    pub fn owns(&self, row: u16) -> bool {
        self.rows.get(usize::from(row)).is_some_and(|r| r.owned)
    }

    /// A clip that is no longer used, to be freed off the audio thread.
    pub fn take_retired(&mut self) -> Option<Box<Clip>> {
        self.retired.pop()
    }

    #[allow(clippy::vec_box)]
    fn retire(retired: &mut Vec<Box<Clip>>, clip: Box<Clip>) {
        if retired.len() < retired.capacity() {
            retired.push(clip);
        } else {
            // Freeing here could stall the audio; this only happens if nobody takes them.
            std::mem::forget(clip);
        }
    }

    fn list(&mut self, row: u16) {
        if let Some(r) = self.rows.get_mut(usize::from(row)) {
            if !r.listed {
                r.listed = true;
                self.active.push(row);
            }
        }
    }

    fn queue(&mut self, row: u16, queued: Queued) {
        let Some(r) = self.rows.get_mut(usize::from(row)) else {
            if let Queued::Launch { clip, .. } = queued {
                Self::retire(&mut self.retired, clip);
            }
            return;
        };
        if let Some(Queued::Launch { clip, .. }) = r.queued.replace(queued) {
            Self::retire(&mut self.retired, clip);
        }
        self.list(row);
    }

    /// Takes a command. [`Command::Remix`] is not the launcher's and is ignored.
    pub fn apply(&mut self, command: Command) {
        match command {
            Command::Launch { row, at, clip } => self.queue(row, Queued::Launch { at, clip }),
            Command::Stop { row, at } => self.queue(row, Queued::Stop { at }),
            Command::Swap { row, clip } => {
                let retired = &mut self.retired;
                let Some(r) = self.rows.get_mut(usize::from(row)) else {
                    return Self::retire(retired, clip);
                };
                if let Some(Queued::Launch { clip: queued, .. }) = r.queued.as_mut() {
                    Self::retire(retired, std::mem::replace(queued, clip));
                } else if let Some(p) = r.current.as_mut() {
                    Self::retire(retired, std::mem::replace(&mut p.clip, clip));
                    // Only the notes of the new loop after the last frame are still to play.
                    let last = p.last;
                    p.find(last + 2.0 * EPS);
                } else {
                    Self::retire(retired, clip);
                }
            }
            Command::Release { row } => {
                let retired = &mut self.retired;
                if let Some(r) = self.rows.get_mut(usize::from(row)) {
                    if let Some(p) = r.current.take() {
                        Self::retire(retired, p.clip);
                    }
                    if let Some(Queued::Launch { clip, .. }) = r.queued.take() {
                        Self::retire(retired, clip);
                    }
                    r.owned = false;
                }
            }
            Command::Remix(_) => {}
        }
    }

    /// Plays one frame at `beat`; `frame_beats` is how far a frame moves the song.
    pub fn tick(&mut self, beat: f64, frame_beats: f64, emit: &mut impl FnMut(Event)) {
        let mut i = 0;
        while i < self.active.len() {
            let row = self.active[i];
            let r = &mut self.rows[usize::from(row)];
            if r.queued.as_ref().is_some_and(|q| q.at() <= beat + EPS) {
                if let Some(old) = r.current.take() {
                    Self::retire(&mut self.retired, old.clip);
                }
                match r.queued.take() {
                    Some(Queued::Launch { at, clip }) => {
                        r.current = Some(Playing::new(clip, at, beat));
                        r.owned = true;
                        emit(Event::Silence { row });
                    }
                    Some(Queued::Stop { .. }) => emit(Event::Silence { row }),
                    None => {}
                }
            }
            let stop_at = r.queued.as_ref().map(Queued::at);
            if let Some(p) = r.current.as_mut() {
                if !play(p, row, beat, frame_beats, stop_at, emit) {
                    if let Some(done) = r.current.take() {
                        Self::retire(&mut self.retired, done.clip);
                    }
                }
            }
            if r.current.is_none() && r.queued.is_none() {
                r.listed = false;
                self.active.swap_remove(i);
            } else {
                i += 1;
            }
        }
    }
}

/// Plays a frame of a row's loop; false once a loop played once has ended.
fn play(
    p: &mut Playing,
    row: u16,
    beat: f64,
    frame_beats: f64,
    stop_at: Option<f64>,
    emit: &mut impl FnMut(Event),
) -> bool {
    let beats = p.clip.beats;
    let looping = p.clip.looping;
    let position = beat - p.at;
    // A loop played once ends; so does one the playhead was moved back before.
    if !looping && !(-LATE_BEATS..beats).contains(&position) {
        return false;
    }
    p.last = beat;
    match &p.clip.content {
        Content::Audio(frames) => {
            if frames.is_empty() {
                return true;
            }
            let at = position.rem_euclid(beats) / beats * frames.len() as f64;
            let first = (at as usize).min(frames.len() - 1);
            let next = if first + 1 < frames.len() {
                first + 1
            } else if looping {
                0
            } else {
                first
            };
            let part = (at - first as f64) as f32;
            let mut gain = (p.age as f32 / FADE).min(1.0);
            let end = match (stop_at, looping) {
                (Some(stop), true) => Some(stop),
                (stop, false) => Some(stop.map_or(p.at + beats, |s| s.min(p.at + beats))),
                (None, true) => None,
            };
            if let Some(end) = end {
                let left = ((end - beat) / frame_beats.max(EPS)) as f32;
                gain *= (left / FADE).clamp(0.0, 1.0);
            }
            let (a, b) = (frames[first], frames[next]);
            emit(Event::Audio {
                row,
                left: (a[0] + (b[0] - a[0]) * part) * gain,
                right: (a[1] + (b[1] - a[1]) * part) * gain,
            });
            p.age = p.age.saturating_add(1);
        }
        Content::Midi(notes) => {
            // The playhead jumped (a cycle, or the user moved it): read from where it is now.
            if beat < p.pass - LATE_BEATS || beat >= p.pass + beats + 1.0 {
                p.pass = p.at + ((beat - p.at) / beats).floor() * beats;
                let into = beat - p.pass - EPS;
                p.next_note = notes.partition_point(|n| n.start < into);
            }
            let mut wrapped = false;
            loop {
                while let Some(n) = notes.get(p.next_note) {
                    if p.pass + n.start > beat + EPS {
                        break;
                    }
                    p.next_note += 1;
                    let mut end_beat = p.pass + n.start + n.len;
                    if let Some(stop) = stop_at {
                        end_beat = end_beat.min(stop);
                    }
                    if !looping {
                        end_beat = end_beat.min(p.at + beats);
                    }
                    emit(Event::NoteOn {
                        row,
                        pitch: n.pitch,
                        vel: n.vel,
                        end_beat,
                    });
                }
                if wrapped || !looping || beat + EPS < p.pass + beats {
                    break;
                }
                p.pass += beats;
                p.next_note = 0;
                wrapped = true;
            }
        }
    }
    true
}

#[cfg(test)]
mod tests;
