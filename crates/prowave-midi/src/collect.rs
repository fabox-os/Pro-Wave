//! Gathers the events of one stream (an SMF track, or one group of a MIDI Clip File) into
//! [`FileTrack`]s: one for each channel, or a single one for an MPE zone.

use crate::file::{
    FileControl, FileNote, FileTrack, MidiFile, MAX_EVENTS, MAX_META, MAX_NOTES, MAX_SYSEX_BYTES,
    MAX_TRACKS,
};
use crate::kind::{PROGRAM_CHANGE, SYSEX_BYTE};
use crate::mpe::{Detector, Zone};
use std::collections::{HashMap, VecDeque};

/// What a whole file has used of its limits.
#[derive(Default)]
pub(crate) struct Totals {
    notes: usize,
    events: usize,
    sysex: usize,
}

pub(crate) struct Collector {
    pub name: String,
    /// Notes sounding: per channel and pitch the start tick, velocity and articulation.
    open: Vec<VecDeque<(u64, u8, u8)>>,
    channels: Vec<FileTrack>,
    /// SysEx has no channel: it goes to the first channel that has notes.
    sysex: Vec<FileControl>,
    lyrics: Vec<(u64, String)>,
    /// Articulation IDs waiting for their note: (tick, channel, pitch).
    arts: HashMap<(u64, u8, u8), u8>,
    detector: Detector,
    zone: Option<Zone>,
}

impl Collector {
    pub fn new() -> Self {
        Self {
            name: String::new(),
            open: vec![VecDeque::new(); 16 * 128],
            channels: Vec::new(),
            sysex: Vec::new(),
            lyrics: Vec::new(),
            arts: HashMap::new(),
            detector: Detector::default(),
            zone: None,
        }
    }

    fn slot(&mut self, chan: u8) -> &mut FileTrack {
        let i = match self.channels.iter().position(|t| t.channel == chan) {
            Some(i) => i,
            None => {
                self.channels.push(FileTrack {
                    channel: chan,
                    ..FileTrack::default()
                });
                self.channels.len() - 1
            }
        };
        &mut self.channels[i]
    }

    /// The articulation the note of `pitch` starting at `tick` on `chan` will have.
    pub fn articulation(&mut self, tick: u64, chan: u8, pitch: u8, id: u8) {
        if self.arts.len() < MAX_EVENTS {
            self.arts.insert((tick, chan & 15, pitch & 127), id);
        }
    }

    pub fn note_on(&mut self, tick: u64, chan: u8, pitch: u8, vel: u8) {
        let (chan, pitch) = (chan & 15, pitch & 127);
        let art = self.arts.remove(&(tick, chan, pitch)).unwrap_or(0);
        self.open[usize::from(chan) * 128 + usize::from(pitch)].push_back((tick, vel.max(1), art));
        self.slot(chan);
    }

    pub fn note_off(&mut self, tick: u64, chan: u8, pitch: u8, totals: &mut Totals) {
        let (chan, pitch) = (chan & 15, pitch & 127);
        let list = &mut self.open[usize::from(chan) * 128 + usize::from(pitch)];
        let Some((start, vel, art)) = list.pop_front() else {
            return;
        };
        if totals.notes < MAX_NOTES {
            totals.notes += 1;
            self.slot(chan).notes.push(FileNote {
                start,
                len: tick.saturating_sub(start),
                pitch,
                vel,
                chan,
                art,
            });
        }
    }

    pub fn control(&mut self, tick: u64, chan: u8, num: u8, val: u16, totals: &mut Totals) {
        let chan = chan & 15;
        if num < 128 {
            if let Some(zone) = self.detector.control(chan, num, val.min(127) as u8) {
                // Zero members switches the zone off again.
                self.zone = (zone.members > 0).then_some(zone);
            }
        }
        if totals.events < MAX_EVENTS {
            totals.events += 1;
            self.slot(chan).controls.push(FileControl {
                tick,
                num,
                val,
                chan,
            });
        }
    }

    /// A program change: the track's starting program when nothing was played before it.
    pub fn program(&mut self, tick: u64, chan: u8, program: u8, totals: &mut Totals) {
        let chan = chan & 15;
        let sounding = (0..128).any(|p| !self.open[usize::from(chan) * 128 + p].is_empty());
        let slot = self.slot(chan);
        if slot.program.is_none() && slot.notes.is_empty() && !sounding {
            slot.program = Some(program & 127);
        } else {
            self.control(tick, chan, PROGRAM_CHANGE, u16::from(program & 127), totals);
        }
    }

    /// A whole System Exclusive message (F0 first, F7 last).
    pub fn sysex(&mut self, tick: u64, message: &[u8], totals: &mut Totals) {
        if totals.sysex + message.len() > MAX_SYSEX_BYTES {
            return;
        }
        totals.sysex += message.len();
        self.sysex.extend(message.iter().map(|&b| FileControl {
            tick,
            num: SYSEX_BYTE,
            val: u16::from(b),
            chan: 0,
        }));
    }

    pub fn lyric(&mut self, tick: u64, text: String) {
        if !text.is_empty() && self.lyrics.len() < MAX_META {
            self.lyrics.push((tick, text));
        }
    }

    /// Ends the notes still sounding at `end` and adds the tracks that have notes to `file`.
    pub fn finish(mut self, end: u64, file: &mut MidiFile, totals: &mut Totals) {
        for chan in 0..16u8 {
            for pitch in 0..128u8 {
                let k = usize::from(chan) * 128 + usize::from(pitch);
                while let Some(&(start, _, _)) = self.open[k].front() {
                    let before = totals.notes;
                    self.note_off(end.max(start + 1), chan, pitch, totals);
                    if totals.notes == before {
                        self.open[k].clear();
                    }
                }
            }
        }
        let mut tracks = std::mem::take(&mut self.channels);
        if let Some(zone) = self.zone {
            let mut all = FileTrack {
                channel: zone.manager(),
                mpe: true,
                own_channels: true,
                ..FileTrack::default()
            };
            for t in tracks {
                all.notes.extend(t.notes);
                all.controls.extend(t.controls);
                all.program = all.program.or(t.program);
            }
            tracks = vec![all];
        }
        tracks.retain(|t| !t.notes.is_empty());
        if let Some(first) = tracks.first_mut() {
            first.controls.append(&mut self.sysex);
            first.lyrics = std::mem::take(&mut self.lyrics);
        }
        let many = tracks.len() > 1;
        for mut t in tracks {
            if file.tracks.len() >= MAX_TRACKS {
                break;
            }
            t.notes.sort_by_key(|n| (n.start, n.pitch));
            // Stable: the bytes of a SysEx message stay in order.
            t.controls.sort_by_key(|c| c.tick);
            t.lyrics.sort_by_key(|l| l.0);
            t.name = if many {
                format!("{} {}", self.name, t.channel + 1)
                    .trim()
                    .to_string()
            } else {
                self.name.clone()
            };
            file.tracks.push(t);
        }
    }
}
