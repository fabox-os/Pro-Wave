//! MIDI recording, as in Logic: while Record and Play are both on, the notes played on a
//! MIDI keyboard go into a new region on the selected instrument track. The region is red and
//! grows with the song position while it is recorded; the Event list shows the notes as they
//! arrive. When playback stops the region takes the track's colour and the song is rebuilt so
//! the new notes play back.

use crate::model::{
    Control, Note, Project, Region, RegionParams, Take, TakeFolder, Track, TrackKind,
    CHANNEL_PRESSURE, NOTE_CHANNEL, PITCH_BEND,
};
use std::collections::HashMap;

/// A note played live, from a MIDI keyboard.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LiveNote {
    On {
        pitch: u8,
        vel: u8,
    },
    Off {
        pitch: u8,
    },
    /// The sustain pedal (controller 64).
    Sustain {
        val: u8,
    },
    /// Pitch bend, 0-16383 (centre 8192).
    Bend {
        val: u16,
    },
    /// The MIDI channel (0-15) of the notes that follow.
    Channel {
        val: u8,
    },
    /// Channel pressure, 0-127.
    Pressure {
        val: u8,
    },
    /// The modulation wheel (controller 1), 0-127.
    Modulation {
        val: u8,
    },
    /// Any other controller.
    Control {
        number: u8,
        val: u8,
    },
    /// An MPE Configuration Message set up a zone of this many member channels (0: off).
    Zone {
        members: u8,
    },
}

/// The controller an event is recorded as, when it is one.
fn control_of(ev: LiveNote) -> Option<(u8, u16)> {
    Some(match ev {
        LiveNote::Sustain { val } => (SUSTAIN, u16::from(val)),
        LiveNote::Bend { val } => (PITCH_BEND, val),
        LiveNote::Pressure { val } => (CHANNEL_PRESSURE, u16::from(val)),
        LiveNote::Modulation { val } => (MODULATION_WHEEL, u16::from(val)),
        LiveNote::Control { number, val } => (number, u16::from(val)),
        LiveNote::On { .. }
        | LiveNote::Off { .. }
        | LiveNote::Channel { .. }
        | LiveNote::Zone { .. } => return None,
    })
}

/// What [`update`] did, for the app to react to (selection, messages).
#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    Nothing,
    /// A new region started recording at (track, region).
    Started(usize, usize),
    /// Recording ended: the region that was kept, or none when nothing was played.
    Finished(Option<(usize, usize)>),
    /// Record was on but there is no instrument track to record on.
    NoTrack,
}

/// The recording in progress.
#[derive(Default)]
pub struct Recorder {
    /// The region being recorded: (track, region).
    target: Option<(usize, usize)>,
    /// Song position, in beats, where the region starts.
    start_beat: f64,
    /// Notes still held down: member channel and pitch to the index of the note in the region.
    open: HashMap<(u8, u8), usize>,
    /// The channel of the last message.
    chan: u8,
    /// MPE input: each note keeps its channel, and so do the bend, pressure and controllers.
    mpe: bool,
    /// Where the sustain pedal is: a recording starts with this, as Logic does.
    pedal: u8,
    /// With the Cycle on: the length of one pass in beats. Every pass is a take.
    cycle_len: Option<f64>,
    /// The passes of a cycle recording that are already over.
    takes: Vec<Take>,
    /// Song position at the last frame, to see the cycle jump back.
    last_pos: f64,
    /// What was played while not recording, for Capture Recording: (song position, note).
    played: Vec<(f64, LiveNote)>,
    /// The transport was running at the last frame.
    was_playing: bool,
    /// Whether the count-in has started in this session (to distinguish before/after).
    count_in: crate::count_in::CountIn,
    /// New Take: the region the next recording adds a take to, and whether it was muted.
    onto: Option<(usize, usize, bool)>,
}

impl Recorder {
    /// The region being recorded now (drawn red).
    pub fn target(&self) -> Option<(usize, usize)> {
        self.target
    }

    pub fn active(&self) -> bool {
        self.target.is_some()
    }

    /// Whether the input is recorded as MPE (Record > MPE Input, or a configuration message).
    pub fn mpe(&self) -> bool {
        self.mpe
    }

    pub fn set_mpe(&mut self, on: bool) {
        self.mpe = on;
    }

    /// Whether the next recording is a new take of a region (see [`Recorder::record_onto`]).
    pub fn takes_a_new_take(&self) -> bool {
        self.onto.is_some()
    }

    /// New Take: the next recording starts at region `r` of track `t` and becomes its newest
    /// take. The region is silent while it is recorded.
    pub fn record_onto(&mut self, p: &mut Project, t: usize, r: usize) {
        let Some(region) = p.tracks.get_mut(t).and_then(|t| t.regions.get_mut(r)) else {
            return;
        };
        self.onto = Some((t, r, region.params.mute));
        region.params.mute = true;
    }

    /// Lets go of the region a New Take was meant for, when no take comes of it.
    pub fn forget_onto(&mut self, p: &mut Project) {
        if let Some((t, r, muted)) = self.onto.take() {
            if let Some(region) = p.tracks.get_mut(t).and_then(|t| t.regions.get_mut(r)) {
                region.params.mute = muted;
            }
        }
    }

    /// New Take while recording: the pass played so far is a take, and the song goes back to
    /// where the recording started for the next one.
    pub fn next_take(&mut self, p: &mut Project) {
        let Some((t, r)) = self.target else { return };
        if !is_recording_region(p, t, r) {
            return;
        }
        let now = (p.position_beats - self.start_beat).max(0.0);
        let now = self.cycle_len.map_or(now, |len| now.min(len));
        end_pass(self, p, t, r, now);
        p.position_beats = self.start_beat;
        self.last_pos = self.start_beat;
    }
}

/// Puts what was played in the current pass aside as a take; the next pass starts empty.
fn end_pass(rec: &mut Recorder, p: &mut Project, t: usize, r: usize, len: f64) {
    let region = &mut p.tracks[t].regions[r];
    for &i in rec.open.values() {
        close(&mut region.notes[i], len);
    }
    rec.open.clear();
    rec.takes.push(Take {
        notes: std::mem::take(&mut region.notes),
        controls: std::mem::take(&mut region.controls),
        audio: None,
    });
    region.controls.push(Control {
        start: 0.0,
        num: SUSTAIN,
        val: u16::from(rec.pedal),
        chan: 0,
    });
}

/// Notes kept for Capture Recording.
const MAX_PLAYED: usize = 20_000;

/// The track to record on: an armed one (R button), else the selected one if it is an
/// instrument, else the first instrument.
fn record_track(p: &Project) -> Option<usize> {
    let is_midi = |t: &crate::model::Track| {
        matches!(
            t.kind,
            TrackKind::Instrument | TrackKind::ExternalMidi | TrackKind::Aria
        )
    };
    p.tracks
        .iter()
        .position(|t| t.rec && is_midi(t))
        .or_else(|| {
            p.tracks
                .get(p.selected_track)
                .filter(|t| is_midi(t))
                .map(|_| p.selected_track)
        })
        .or_else(|| p.tracks.iter().position(is_midi))
}

/// Call once per frame with the notes played since the last one.
pub fn update(rec: &mut Recorder, p: &mut Project, input: &[LiveNote]) -> Outcome {
    let active = rec.active();
    let want = crate::count_in::wants_recording(p, &mut rec.count_in, active);
    remember_played(rec, p, input, want);
    let pedal_before = rec.pedal;
    for ev in input {
        match *ev {
            LiveNote::Sustain { val } => rec.pedal = val,
            LiveNote::Zone { members } => rec.mpe = members > 0,
            _ => {}
        }
    }
    match (rec.target, want) {
        (None, false) => Outcome::Nothing,
        (None, true) => start(rec, p, pedal_before),
        (Some(_), false) => finish(rec, p),
        (Some((t, r)), true) => {
            // The region being recorded has a name that starts with `*`. If it is not there
            // (the track or the region was deleted or moved), the recording is given up rather
            // than written into another region.
            if !is_recording_region(p, t, r) {
                rec.forget_onto(p);
                *rec = Recorder {
                    mpe: rec.mpe,
                    ..Recorder::default()
                };
                return Outcome::Finished(None);
            }
            record(rec, p, t, r, input);
            Outcome::Nothing
        }
    }
}

/// Keeps what is played along with the song and not recorded. Starting the song again, or
/// the cycle jumping back, begins a new performance.
fn remember_played(rec: &mut Recorder, p: &Project, input: &[LiveNote], recording: bool) {
    let now = p.position_beats;
    if p.playing {
        let jumped = rec.played.last().is_some_and(|(at, _)| *at > now + 0.25);
        if !rec.was_playing || jumped {
            rec.played.clear();
        }
        if !recording {
            let room = MAX_PLAYED.saturating_sub(rec.played.len());
            rec.played
                .extend(input.iter().take(room).map(|note| (now, *note)));
        }
    }
    rec.was_playing = p.playing;
}

/// Capture Recording: makes a region of what was just played on the record track, starting
/// at the bar of the first note. Returns (track, region), or `None` if nothing was played.
pub fn capture(rec: &mut Recorder, p: &mut Project) -> Option<(usize, usize)> {
    let t = record_track(p)?;
    let played = std::mem::take(&mut rec.played);
    let first = played.iter().find_map(|(at, note)| match note {
        LiveNote::On { .. } => Some(*at),
        _ => None,
    })?;
    let bar = p.beats_to_bar(first).floor();
    let start = p.bar_to_beats(bar);
    let last = played.last().map_or(first, |(at, _)| *at);
    let mut notes: Vec<Note> = Vec::new();
    let mut controls: Vec<Control> = Vec::new();
    let mut open: HashMap<(u8, u8), usize> = HashMap::new();
    let mut chan = 0;
    for (at, note) in played {
        let now = at - start;
        let member = if rec.mpe { chan } else { 0 };
        match note {
            LiveNote::On { pitch, vel } => {
                if chooses_by_channel(&p.tracks[t]) {
                    note_channel(&mut controls, now as f32, chan);
                }
                if let Some(i) = open.insert((member, pitch), notes.len()) {
                    close(&mut notes[i], now);
                }
                notes.push(Note {
                    start: now as f32,
                    len: MIN_LEN,
                    pitch,
                    vel,
                    art: 0,
                    chan: member,
                });
            }
            LiveNote::Off { pitch } => {
                if let Some(i) = open.remove(&(member, pitch)) {
                    close(&mut notes[i], now);
                }
            }
            LiveNote::Channel { val } => chan = val,
            other => {
                if let Some((num, val)) = control_of(other) {
                    controls.push(Control {
                        start: now as f32,
                        num,
                        val,
                        chan: if num == SUSTAIN { 0 } else { member },
                    });
                }
            }
        }
    }
    for i in open.into_values() {
        close(&mut notes[i], last - start);
    }
    let end = notes.iter().map(|n| n.start + n.len).fold(0.0, f32::max);
    let bars = (p.beats_to_bar(start + f64::from(end)) - bar)
        .ceil()
        .max(1.0);
    let track = &mut p.tracks[t];
    track.regions.push(Region {
        name: track.name.clone(),
        start_bar: bar as f32 + 1.0,
        len_bars: bars as f32,
        notes,
        controls,
        folder: None,
        generated: None,
        aria: None,
        auto: Default::default(),
        audio: None,
        params: RegionParams::default(),
    });
    let r = track.regions.len() - 1;
    p.selected_track = t;
    p.song_rev += 1;
    Some((t, r))
}

/// Whether region `r` of track `t` is the one being recorded (its name starts with `*`).
fn is_recording_region(p: &Project, t: usize, r: usize) -> bool {
    p.tracks
        .get(t)
        .and_then(|t| t.regions.get(r))
        .is_some_and(|region| region.name.starts_with('*'))
}

fn start(rec: &mut Recorder, p: &mut Project, pedal: u8) -> Outcome {
    let onto = rec.onto.and_then(|(t, r, _)| {
        let region = p.tracks.get(t)?.regions.get(r)?;
        Some((t, p.region_start_beats(region), p.region_len_beats(region)))
    });
    let Some(t) = onto.map(|o| o.0).or_else(|| record_track(p)) else {
        p.recording = false;
        return Outcome::NoTrack;
    };
    // With the Cycle on, recording from inside it fills the cycle: each pass is a take.
    let cycle = (onto.is_none()
        && p.cycle
        && p.cycle_end > p.cycle_start
        && (p.cycle_start..p.cycle_end).contains(&p.position_beats))
    .then_some(p.cycle_end - p.cycle_start);
    let start = if let Some((_, start, _)) = onto {
        start
    } else if cycle.is_some() {
        p.cycle_start
    } else {
        p.position_beats.max(0.0)
    };
    let name = format!("*{}", p.tracks[t].name);
    let (start_bar, len_bars) = (
        p.beats_to_bar(start) as f32 + 1.0,
        cycle.map_or(0.01, |len| bars_between(p, start, len)),
    );
    p.tracks[t].regions.push(Region {
        name,
        start_bar,
        len_bars,
        notes: Vec::new(),
        // Logic begins every recording with the pedal's state.
        controls: vec![Control {
            start: 0.0,
            num: SUSTAIN,
            val: u16::from(pedal),
            chan: 0,
        }],
        folder: None,
        generated: None,
        aria: None,
        auto: Default::default(),
        audio: None,
        params: RegionParams::default(),
    });
    let r = p.tracks[t].regions.len() - 1;
    *rec = Recorder {
        target: Some((t, r)),
        start_beat: start,
        pedal: rec.pedal,
        chan: rec.chan,
        mpe: rec.mpe,
        cycle_len: cycle,
        last_pos: p.position_beats,
        onto: rec.onto,
        // The attempt goes on: it has had its count-in.
        count_in: rec.count_in,
        ..Recorder::default()
    };
    p.selected_track = t;
    Outcome::Started(t, r)
}

/// How many bars `len` quarter notes are when they start at `start` (a bar can be longer or
/// shorter than the next when the signature changes).
fn bars_between(p: &Project, start: f64, len: f64) -> f32 {
    (p.beats_to_bar(start + len) - p.beats_to_bar(start)) as f32
}

fn chooses_by_channel(t: &Track) -> bool {
    use prowave_instruments::Kind;
    t.synth
        .as_ref()
        .is_some_and(|s| matches!(s.kind, Kind::Strings | Kind::Horns))
}

/// Writes down the channel when it is not the one of the notes before (the first is channel 1).
fn note_channel(controls: &mut Vec<Control>, start: f32, val: u8) {
    let last = controls.iter().rev().find(|c| c.num == NOTE_CHANNEL);
    if last.map_or(0, |c| c.val) != u16::from(val) {
        controls.push(Control {
            start,
            num: NOTE_CHANNEL,
            val: u16::from(val),
            chan: 0,
        });
    }
}

fn record(rec: &mut Recorder, p: &mut Project, t: usize, r: usize, input: &[LiveNote]) {
    let raw = p.position_beats;
    // Autopunch: outside the punch range only the ends of held notes are taken.
    let punch = crate::punch::range(p);
    let punched_in = punch.is_none_or(|(a, b)| (a..b).contains(&raw));
    // The cycle jumped back: the pass is over and the next one is a new take.
    if let Some(len) = rec.cycle_len {
        if raw + 0.25 < rec.last_pos {
            end_pass(rec, p, t, r, len);
        }
    }
    let channels = chooses_by_channel(&p.tracks[t]);
    let region = &mut p.tracks[t].regions[r];
    rec.last_pos = raw;
    // The playhead can be before the start (the cycle), or past the end of the cycle.
    let mut now = (raw - rec.start_beat).max(0.0);
    if let Some(len) = rec.cycle_len {
        now = now.min(len);
    }
    // Punched out: held notes end at the punch.
    if let Some((_, b)) = punch.filter(|&(_, b)| raw >= b) {
        for i in rec.open.values() {
            close(&mut region.notes[*i], (b - rec.start_beat).max(0.0));
        }
        rec.open.clear();
    }
    for ev in input {
        let member = if rec.mpe { rec.chan } else { 0 };
        if !punched_in && !matches!(ev, LiveNote::Off { .. } | LiveNote::Channel { .. }) {
            continue;
        }
        match *ev {
            LiveNote::On { pitch, vel } => {
                if channels {
                    note_channel(&mut region.controls, now as f32, rec.chan);
                }
                if let Some(i) = rec.open.remove(&(member, pitch)) {
                    close(&mut region.notes[i], now);
                }
                region.notes.push(Note {
                    start: now as f32,
                    len: MIN_LEN,
                    pitch,
                    vel,
                    art: 0,
                    chan: member,
                });
                rec.open.insert((member, pitch), region.notes.len() - 1);
            }
            LiveNote::Off { pitch } => {
                if let Some(i) = rec.open.remove(&(member, pitch)) {
                    close(&mut region.notes[i], now);
                }
            }
            LiveNote::Channel { val } => rec.chan = val,
            other => {
                if let Some((num, val)) = control_of(other) {
                    region.controls.push(Control {
                        start: now as f32,
                        num,
                        val,
                        chan: if num == SUSTAIN { 0 } else { member },
                    });
                }
            }
        }
    }
    // Held notes keep growing, and so does the region.
    for &i in rec.open.values() {
        close(&mut region.notes[i], now);
    }
    if rec.cycle_len.is_none() {
        let bars = bars_between(p, rec.start_beat, now).max(0.01);
        let region = &mut p.tracks[t].regions[r];
        // Earlier takes keep the region at least as long as they ran.
        region.len_bars = if rec.takes.is_empty() {
            bars
        } else {
            region.len_bars.max(bars)
        };
    }
}

/// The sustain pedal's controller number.
pub const SUSTAIN: u8 = 64;
/// The modulation wheel's controller number.
pub const MODULATION_WHEEL: u8 = 1;

/// The shortest note, in beats (a 64th note).
const MIN_LEN: f32 = 0.0625;

fn close(note: &mut Note, now: f64) {
    note.len = ((now as f32) - note.start).max(MIN_LEN);
}

fn finish(rec: &mut Recorder, p: &mut Project) -> Outcome {
    let Some((t, r)) = rec.target.take() else {
        return Outcome::Nothing;
    };
    if rec.onto.is_some() {
        return finish_onto(rec, p, t, r);
    }
    let open = std::mem::take(&mut rec.open);
    let mut cycle_len = rec.cycle_len.take();
    let earlier = std::mem::take(&mut rec.takes);
    p.recording = false;
    let mut now = (p.position_beats - rec.start_beat).max(0.0);
    if let Some(len) = cycle_len {
        now = now.min(len);
    }
    if !is_recording_region(p, t, r) {
        return Outcome::Finished(None);
    }
    // Takes made with New Take without a cycle are as long as the longest one, in whole bars.
    if cycle_len.is_none() && !earlier.is_empty() {
        let region = &p.tracks[t].regions[r];
        let longest = earlier
            .iter()
            .flat_map(|take| &take.notes)
            .chain(&region.notes)
            .map(|n| f64::from(n.start + n.len))
            .fold(now, f64::max);
        let bars = bars_between(p, rec.start_beat, longest).ceil().max(1.0);
        let start_bar = p.beats_to_bar(rec.start_beat);
        cycle_len = Some(p.bar_to_beats(start_bar + f64::from(bars)) - rec.start_beat);
    }
    let bars_between_len = cycle_len.map_or(0.0, |len| bars_between(p, rec.start_beat, len));
    let region = &mut p.tracks[t].regions[r];
    for i in open.into_values() {
        close(&mut region.notes[i], now);
    }
    if let Some(len) = cycle_len {
        // Every pass is a take; the passes where nothing was played are dropped.
        let mut takes = earlier;
        takes.push(Take {
            notes: std::mem::take(&mut region.notes),
            controls: std::mem::take(&mut region.controls),
            audio: None,
        });
        takes.retain(|t| !t.notes.is_empty());
        region.len_bars = bars_between_len;
        region.name = region.name.trim_start_matches('*').to_string();
        match takes.len() {
            0 => {
                p.tracks[t].regions.remove(r);
                return Outcome::Finished(None);
            }
            1 => {
                let take = takes.remove(0);
                region.notes = take.notes;
                region.controls = take.controls;
            }
            _ => {
                let folder = TakeFolder::new(takes, len as f32);
                folder.apply(&mut region.notes, &mut region.controls);
                region.folder = Some(folder);
            }
        }
        p.song_rev += 1;
        return Outcome::Finished(Some((t, r)));
    }
    if region.notes.is_empty() {
        p.tracks[t].regions.remove(r);
        return Outcome::Finished(None);
    }
    // The region ends on a bar line, covering everything that was played.
    let end = region
        .notes
        .iter()
        .map(|n| (n.start + n.len) as f64)
        .chain(region.controls.iter().map(|c| c.start as f64))
        .fold(now, f64::max);
    let end_bars = bars_between(p, rec.start_beat, end);
    let region = &mut p.tracks[t].regions[r];
    region.len_bars = end_bars.ceil().max(1.0);
    region.name = region.name.trim_start_matches('*').to_string();
    p.song_rev += 1;
    Outcome::Finished(Some((t, r)))
}

/// Ends a New Take recording: what was played is added to the region as its newest take.
fn finish_onto(rec: &mut Recorder, p: &mut Project, t: usize, r: usize) -> Outcome {
    let open = std::mem::take(&mut rec.open);
    rec.cycle_len = None;
    let earlier = std::mem::take(&mut rec.takes);
    p.recording = false;
    let now = (p.position_beats - rec.start_beat).max(0.0);
    let Some((onto_t, onto_r, _)) = rec.onto else {
        return Outcome::Finished(None);
    };
    rec.forget_onto(p);
    if !is_recording_region(p, t, r) {
        return Outcome::Finished(None);
    }
    let mut recorded = p.tracks[t].regions.remove(r);
    for i in open.into_values() {
        close(&mut recorded.notes[i], now);
    }
    let Some(len) = p
        .tracks
        .get(onto_t)
        .and_then(|t| t.regions.get(onto_r))
        .map(|region| p.region_len_beats(region) as f32)
    else {
        return Outcome::Finished(None);
    };
    let mut takes = earlier;
    takes.push(Take {
        notes: recorded.notes,
        controls: recorded.controls,
        audio: None,
    });
    for take in &mut takes {
        take.notes.retain(|n| n.start < len);
        for n in &mut take.notes {
            n.len = n.len.min(len - n.start);
        }
        take.controls.retain(|c| c.start < len);
    }
    takes.retain(|take| !take.notes.is_empty());
    if takes.is_empty() {
        return Outcome::Finished(Some((onto_t, onto_r)));
    }
    let region = &mut p.tracks[onto_t].regions[onto_r];
    let mut folder = region.folder.take().unwrap_or_else(|| {
        let first = Take {
            notes: region.notes.clone(),
            controls: region.controls.clone(),
            audio: None,
        };
        TakeFolder::new(vec![first], len)
    });
    folder.takes.extend(takes);
    let newest = folder.takes.len() - 1;
    folder.swipe(newest, 0.0, folder.len);
    folder.apply(&mut region.notes, &mut region.controls);
    region.folder = Some(folder);
    region.generated = None;
    p.song_rev += 1;
    Outcome::Finished(Some((onto_t, onto_r)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Track;

    fn project() -> Project {
        let mut p = Project::empty();
        p.count_in = false;
        p.tracks.truncate(1);
        p.tracks[0].regions.clear();
        p
    }

    fn on(pitch: u8) -> LiveNote {
        LiveNote::On { pitch, vel: 100 }
    }

    fn off(pitch: u8) -> LiveNote {
        LiveNote::Off { pitch }
    }

    #[test]
    fn autopunch_takes_only_the_notes_between_the_punch_points() {
        let mut p = project();
        (p.autopunch, p.punch_start, p.punch_end) = (true, 2.0, 4.0);
        let mut rec = Recorder::default();
        p.recording = true;
        p.playing = true;
        p.position_beats = 0.0;
        update(&mut rec, &mut p, &[]);
        for (beat, input) in [
            (1.0, vec![on(60), off(60)]),
            (2.5, vec![on(62)]),
            (3.0, vec![off(62)]),
            (3.5, vec![on(64)]),
            (4.5, vec![on(65)]),
        ] {
            p.position_beats = beat;
            update(&mut rec, &mut p, &input);
        }
        p.playing = false;
        let Outcome::Finished(Some((t, r))) = update(&mut rec, &mut p, &[]) else {
            panic!("a region");
        };
        let notes = &p.tracks[t].regions[r].notes;
        let heard: Vec<(u8, f32, f32)> = notes.iter().map(|n| (n.pitch, n.start, n.len)).collect();
        assert_eq!(heard, vec![(62, 2.5, 0.5), (64, 3.5, 0.5)], "{heard:?}");
    }

    #[test]
    fn the_channel_is_written_when_it_changes_on_an_orchestra_track() {
        use crate::model::NOTE_CHANNEL;
        use crate::synth_use::SynthUse;
        use prowave_instruments::Kind;
        let played = [
            LiveNote::Channel { val: 0 },
            on(60),
            LiveNote::Channel { val: 2 },
            on(62),
            LiveNote::Channel { val: 2 },
            on(64),
            LiveNote::Channel { val: 0 },
            on(65),
        ];
        for (kind, expected) in [
            (Some(Kind::Strings), &[2, 0][..]),
            (Some(Kind::Organ), &[][..]),
            (None, &[][..]),
        ] {
            let mut p = project();
            p.tracks[0].synth = kind.map(SynthUse::new);
            let mut rec = Recorder::default();
            p.recording = true;
            p.playing = true;
            update(&mut rec, &mut p, &[]);
            update(&mut rec, &mut p, &played);
            let channels: Vec<u16> = p.tracks[0].regions[0]
                .controls
                .iter()
                .filter(|c| c.num == NOTE_CHANNEL)
                .map(|c| c.val)
                .collect();
            assert_eq!(channels, expected, "{kind:?}");
        }
    }

    #[test]
    fn nothing_happens_unless_record_and_play_are_both_on() {
        let mut p = project();
        let mut rec = Recorder::default();
        p.recording = true;
        assert_eq!(update(&mut rec, &mut p, &[]), Outcome::Nothing);
        p.recording = false;
        p.playing = true;
        assert_eq!(update(&mut rec, &mut p, &[]), Outcome::Nothing);
        assert!(p.tracks[0].regions.is_empty());
    }

    #[test]
    fn recording_makes_a_red_region_that_grows_and_keeps_the_notes() {
        let mut p = project();
        let mut rec = Recorder::default();
        p.recording = true;
        p.playing = true;
        p.position_beats = 8.0;
        assert_eq!(update(&mut rec, &mut p, &[]), Outcome::Started(0, 0));
        assert_eq!(rec.target(), Some((0, 0)));
        assert!(p.tracks[0].regions[0].name.starts_with('*'));
        assert_eq!(p.tracks[0].regions[0].start_bar, 3.0);

        p.position_beats = 9.0;
        update(&mut rec, &mut p, &[on(60)]);
        p.position_beats = 10.0;
        update(&mut rec, &mut p, &[on(64), off(60)]);
        p.position_beats = 11.5;
        update(&mut rec, &mut p, &[off(64)]);
        let r = &p.tracks[0].regions[0];
        assert_eq!(r.notes.len(), 2);
        assert_eq!((r.notes[0].start, r.notes[0].len), (1.0, 1.0));
        assert_eq!((r.notes[1].start, r.notes[1].len), (2.0, 1.5));
        assert!((r.len_bars - 3.5 / 4.0).abs() < 1e-6, "{}", r.len_bars);

        // Stop: the region turns into a normal one, ending on a bar line.
        p.playing = false;
        let rev = p.song_rev;
        assert_eq!(
            update(&mut rec, &mut p, &[]),
            Outcome::Finished(Some((0, 0)))
        );
        assert!(!rec.active());
        assert!(!p.recording);
        let r = &p.tracks[0].regions[0];
        assert!(!r.name.starts_with('*'));
        assert_eq!(r.len_bars, 1.0);
        assert_eq!(p.song_rev, rev + 1, "the engine song is rebuilt");
    }

    #[test]
    fn held_notes_are_closed_when_recording_stops() {
        let mut p = project();
        let mut rec = Recorder::default();
        p.recording = true;
        p.playing = true;
        update(&mut rec, &mut p, &[]);
        p.position_beats = 1.0;
        update(&mut rec, &mut p, &[on(60)]);
        p.position_beats = 3.0;
        p.playing = false;
        update(&mut rec, &mut p, &[]);
        let n = &p.tracks[0].regions[0].notes[0];
        assert_eq!((n.start, n.len), (1.0, 2.0));
    }

    #[test]
    fn an_empty_recording_leaves_no_region() {
        let mut p = project();
        let mut rec = Recorder::default();
        p.recording = true;
        p.playing = true;
        update(&mut rec, &mut p, &[]);
        p.playing = false;
        assert_eq!(update(&mut rec, &mut p, &[]), Outcome::Finished(None));
        assert!(p.tracks[0].regions.is_empty());
    }

    #[test]
    fn record_needs_an_instrument_track() {
        let mut p = Project::empty();
        p.count_in = false;
        p.tracks.clear();
        p.recording = true;
        p.playing = true;
        let mut rec = Recorder::default();
        assert_eq!(update(&mut rec, &mut p, &[]), Outcome::NoTrack);
        assert!(!p.recording);
    }

    #[test]
    fn a_deleted_region_ends_the_recording_without_a_panic() {
        let mut p = project();
        let mut rec = Recorder::default();
        p.recording = true;
        p.playing = true;
        update(&mut rec, &mut p, &[]);
        p.tracks[0].regions.clear();
        assert_eq!(update(&mut rec, &mut p, &[on(60)]), Outcome::Finished(None));
        assert!(!rec.active());
    }

    #[test]
    fn the_modulation_wheel_and_the_pitch_bend_from_the_typing_keys_are_recorded_as_controls() {
        let mut p = project();
        let mut rec = Recorder::default();
        p.recording = true;
        p.playing = true;
        update(&mut rec, &mut p, &[]);
        p.position_beats = 1.0;
        update(
            &mut rec,
            &mut p,
            &[
                on(60),
                LiveNote::Modulation { val: 76 },
                LiveNote::Bend { val: 16383 },
            ],
        );
        let controls = &p.tracks[0].regions[0].controls;
        assert!(controls
            .iter()
            .any(|c| c.num == MODULATION_WHEEL && c.val == 76));
        assert!(controls
            .iter()
            .any(|c| c.num == PITCH_BEND && c.val == 16383));
        // (A recording also starts with the pedal's state.)
        assert!(controls.len() >= 2);
    }

    #[test]
    fn the_sustain_pedal_is_recorded_and_a_recording_starts_with_its_state() {
        let mut p = project();
        let mut rec = Recorder::default();
        // The pedal is down before recording starts.
        update(&mut rec, &mut p, &[LiveNote::Sustain { val: 127 }]);
        p.recording = true;
        p.playing = true;
        p.position_beats = 4.0;
        update(&mut rec, &mut p, &[]);
        assert_eq!(
            p.tracks[0].regions[0].controls,
            vec![Control {
                start: 0.0,
                num: SUSTAIN,
                val: 127,
                chan: 0,
            }]
        );
        p.position_beats = 5.0;
        update(&mut rec, &mut p, &[on(60), LiveNote::Sustain { val: 0 }]);
        let r = &p.tracks[0].regions[0];
        assert_eq!(r.controls.len(), 2);
        assert_eq!((r.controls[1].start, r.controls[1].val), (1.0, 0));
        p.playing = false;
        update(&mut rec, &mut p, &[]);
        assert_eq!(p.tracks[0].regions[0].controls.len(), 2);
    }

    #[test]
    fn cycle_recording_makes_a_take_per_pass_and_a_take_folder() {
        let mut p = project();
        p.cycle = true;
        p.cycle_start = 8.0;
        p.cycle_end = 16.0;
        let mut rec = Recorder::default();
        p.recording = true;
        p.playing = true;
        p.position_beats = 8.0;
        assert_eq!(update(&mut rec, &mut p, &[]), Outcome::Started(0, 0));
        let r = &p.tracks[0].regions[0];
        assert_eq!(r.start_bar, 3.0, "the region fills the cycle");
        assert_eq!(r.len_bars, 2.0);

        // First pass: notes at beats 1 and 3 of the cycle.
        p.position_beats = 9.0;
        update(&mut rec, &mut p, &[on(60)]);
        p.position_beats = 11.0;
        update(&mut rec, &mut p, &[off(60), on(62)]);
        p.position_beats = 15.5;
        update(&mut rec, &mut p, &[off(62)]);
        // The cycle jumps back: second pass with one note at beat 2.
        p.position_beats = 8.1;
        update(&mut rec, &mut p, &[]);
        p.position_beats = 10.0;
        update(&mut rec, &mut p, &[on(64)]);
        p.position_beats = 12.0;
        update(&mut rec, &mut p, &[off(64)]);

        p.playing = false;
        assert_eq!(
            update(&mut rec, &mut p, &[]),
            Outcome::Finished(Some((0, 0)))
        );
        let r = &p.tracks[0].regions[0];
        let f = r.folder.as_ref().expect("two passes make a take folder");
        assert_eq!(f.takes.len(), 2);
        assert_eq!(f.takes[0].notes.len(), 2);
        assert_eq!(f.takes[1].notes.len(), 1);
        assert_eq!(f.comp.len(), 1);
        assert_eq!(f.comp[0].take, 1, "the last take plays to begin with");
        assert_eq!(r.notes.len(), 1);
        assert_eq!(r.len_bars, 2.0);
        assert!(!r.name.starts_with('*'));
    }

    #[test]
    fn one_cycle_pass_is_an_ordinary_region_and_empty_passes_are_dropped() {
        let mut p = project();
        p.cycle = true;
        p.cycle_start = 0.0;
        p.cycle_end = 8.0;
        let mut rec = Recorder::default();
        p.recording = true;
        p.playing = true;
        update(&mut rec, &mut p, &[]);
        p.position_beats = 2.0;
        update(&mut rec, &mut p, &[on(60)]);
        p.position_beats = 3.0;
        update(&mut rec, &mut p, &[off(60)]);
        // An empty second pass, then stop.
        p.position_beats = 0.2;
        update(&mut rec, &mut p, &[]);
        p.position_beats = 1.0;
        p.playing = false;
        update(&mut rec, &mut p, &[]);
        let r = &p.tracks[0].regions[0];
        assert!(r.folder.is_none());
        assert_eq!(r.notes.len(), 1);
    }

    #[test]
    fn a_region_that_moved_is_never_written_into() {
        let mut p = Project::empty();
        p.count_in = false;
        p.tracks.truncate(1);
        p.tracks[0].regions.clear();
        let mut other = Track::new("Other", TrackKind::Instrument);
        other.regions.push(Region {
            name: "Mine".into(),
            start_bar: 1.0,
            len_bars: 1.0,
            notes: Vec::new(),
            controls: Vec::new(),
            folder: None,
            generated: None,
            aria: None,
            auto: Default::default(),
            audio: None,
            params: RegionParams::default(),
        });
        let mut rec = Recorder::default();
        p.recording = true;
        p.playing = true;
        update(&mut rec, &mut p, &[]);
        // The track with the recording is deleted and another one takes its place.
        p.tracks.remove(0);
        p.tracks.insert(0, other);
        p.position_beats = 2.0;
        assert_eq!(
            update(&mut rec, &mut p, &[on(60)]),
            Outcome::Finished(None),
            "the recording is given up"
        );
        assert!(
            p.tracks[0].regions[0].notes.is_empty(),
            "the note went nowhere"
        );
        assert_eq!(p.tracks[0].regions[0].name, "Mine");
        assert!(!rec.active());
    }

    #[test]
    fn an_armed_instrument_records_whichever_track_is_selected() {
        let mut p = project();
        p.tracks.push(Track::new("Keys", TrackKind::Instrument));
        assert_eq!(
            record_track(&p),
            Some(0),
            "nothing armed: the selected track"
        );
        p.tracks[1].rec = true;
        assert_eq!(record_track(&p), Some(1));
    }

    #[test]
    fn recording_waits_for_the_count_in() {
        let mut p = project();
        let mut rec = Recorder::default();
        p.recording = true;
        p.playing = true;
        p.counting_in = true;
        assert_eq!(update(&mut rec, &mut p, &[]), Outcome::Nothing);
        assert!(!rec.active());
        p.counting_in = false;
        assert!(matches!(
            update(&mut rec, &mut p, &[]),
            Outcome::Started(..)
        ));
    }

    #[test]
    fn an_aborted_count_in_does_not_start_the_next_recording_early() {
        let mut p = project();
        p.count_in = true;
        let mut rec = Recorder::default();

        // First attempt: the count-in starts, then the user stops before a take begins.
        p.recording = true;
        p.playing = true;
        p.counting_in = true;
        assert_eq!(update(&mut rec, &mut p, &[]), Outcome::Nothing);
        p.playing = false;
        p.recording = false;
        assert_eq!(update(&mut rec, &mut p, &[]), Outcome::Nothing);

        // The next attempt, in the frame before sync sends CountIn, must still wait.
        p.recording = true;
        p.playing = true;
        p.counting_in = false;
        assert_eq!(
            update(&mut rec, &mut p, &[]),
            Outcome::Nothing,
            "a stale count-in must not start a take"
        );
        assert!(!rec.active());

        // It starts only when the new count-in has finished.
        p.counting_in = true;
        assert_eq!(update(&mut rec, &mut p, &[]), Outcome::Nothing);
        p.counting_in = false;
        assert!(matches!(
            update(&mut rec, &mut p, &[]),
            Outcome::Started(..)
        ));
    }

    #[test]
    fn capture_makes_a_region_of_what_was_played_along_with_the_song() {
        let mut p = project();
        let mut rec = Recorder::default();
        p.playing = true;
        p.position_beats = 5.0;
        update(&mut rec, &mut p, &[LiveNote::On { pitch: 60, vel: 90 }]);
        p.position_beats = 6.0;
        update(&mut rec, &mut p, &[LiveNote::Off { pitch: 60 }]);
        p.playing = false;
        update(&mut rec, &mut p, &[]);
        let rev = p.song_rev;

        assert_eq!(capture(&mut rec, &mut p), Some((0, 0)));
        let region = &p.tracks[0].regions[0];
        assert_eq!(
            (region.start_bar, region.len_bars),
            (2.0, 1.0),
            "bar 2 of 4/4"
        );
        assert_eq!(region.notes.len(), 1);
        assert_eq!((region.notes[0].start, region.notes[0].len), (1.0, 1.0));
        assert_eq!(region.notes[0].pitch, 60);
        assert_eq!(p.song_rev, rev + 1);
        assert_eq!(capture(&mut rec, &mut p), None, "captured once");
    }

    #[test]
    fn playing_the_song_again_starts_a_new_performance() {
        let mut p = project();
        let mut rec = Recorder::default();
        p.playing = true;
        update(&mut rec, &mut p, &[LiveNote::On { pitch: 60, vel: 90 }]);
        p.playing = false;
        update(&mut rec, &mut p, &[]);
        p.playing = true;
        update(&mut rec, &mut p, &[]);
        assert_eq!(capture(&mut rec, &mut p), None);
    }

    #[test]
    fn mpe_input_keeps_each_notes_channel_and_expression() {
        let mut p = project();
        let mut rec = Recorder::default();
        p.recording = true;
        p.playing = true;
        update(&mut rec, &mut p, &[LiveNote::Zone { members: 15 }]);
        assert!(rec.mpe());
        let channel = |val| LiveNote::Channel { val };
        update(
            &mut rec,
            &mut p,
            &[
                channel(1),
                on(60),
                channel(2),
                on(60),
                channel(1),
                LiveNote::Bend { val: 9000 },
                channel(2),
                LiveNote::Control {
                    number: 74,
                    val: 33,
                },
                LiveNote::Sustain { val: 127 },
            ],
        );
        p.position_beats = 1.0;
        update(&mut rec, &mut p, &[channel(2), off(60)]);
        p.position_beats = 2.0;
        update(&mut rec, &mut p, &[channel(1), off(60)]);
        let r = &p.tracks[0].regions[0];
        let notes: Vec<(u8, f32)> = r.notes.iter().map(|n| (n.chan, n.len)).collect();
        assert_eq!(notes, [(1, 2.0), (2, 1.0)], "the same key on two channels");
        let got: Vec<(u8, u16, u8)> = r
            .controls
            .iter()
            .map(|c| (c.num, c.val, c.chan))
            .filter(|c| c.0 != SUSTAIN || c.1 > 0)
            .collect();
        assert_eq!(got, [(PITCH_BEND, 9000, 1), (74, 33, 2), (SUSTAIN, 127, 0)]);
    }
}
