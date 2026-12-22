//! Controllers on the tracks that play inside the engine: the wheels, pedal and volume of the
//! built-in synth patches, and the per-note expression (bend, pressure, timbre) of MPE member
//! channels on every instrument.
//!
//! A note or a controller of a member channel is announced the way it is for an external
//! instrument: [`NOTE_OUT_CHANNEL`] before the note, [`CONTROL_OUT_CHANNEL`] before the
//! controller.

use super::{ControlEvent, EngineCore, MAX_TRACKS};
use crate::soundfont::PITCH_BEND_CONTROL;
use prowave_instruments::{
    NoteExpression, ARTICULATION_CONTROL, CHANNEL_CONTROL, CONTROL_OUT_CHANNEL, NOTE_OUT_CHANNEL,
    PRESSURE,
};

const CHANNELS: usize = 16;
/// The bend range of a member channel in semitones: the MPE default.
const MEMBER_RANGE: f32 = 48.0;
/// The bend range of a built-in synth patch's own wheel in semitones.
const WHEEL_RANGE: f32 = 2.0;
/// The controller MPE sends a finger's up-and-down movement as.
const TIMBRE: u8 = 74;

/// What the keyboard's wheels and pedal do to a built-in synth patch.
#[derive(Clone, Copy)]
pub(super) struct Wheels {
    /// Semitones.
    pub bend: f32,
    /// The modulation wheel, 0 to 1.
    pub wheel: f32,
    /// Channel pressure, 0 to 1.
    pressure: f32,
    /// Channel volume and expression (controllers 7 and 11), 0 to 1.
    volume: f32,
    expression: f32,
    pub pedal: bool,
    /// A controller of the song moved them: they go back when the song stops or jumps.
    song: bool,
}

impl Default for Wheels {
    fn default() -> Self {
        Self {
            bend: 0.0,
            wheel: 0.0,
            pressure: 0.0,
            volume: 1.0,
            expression: 1.0,
            pedal: false,
            song: false,
        }
    }
}

impl Wheels {
    /// What they do to a voice's level.
    pub fn gain(&self) -> f32 {
        self.volume * self.volume * self.expression * self.expression * (1.0 + self.pressure)
    }

    fn take(&mut self, number: u8, value: u16) {
        let unit = f32::from(value.min(127)) / 127.0;
        match number {
            PITCH_BEND_CONTROL => {
                let v = f32::from(value.min(16_383));
                self.bend = (v - 8192.0) / 8192.0 * WHEEL_RANGE;
            }
            PRESSURE => self.pressure = unit,
            1 => self.wheel = unit,
            7 => self.volume = unit,
            11 => self.expression = unit,
            64 => self.pedal = value >= 64,
            _ => {}
        }
    }
}

/// The expression state of every track. Made off the audio thread; nothing in it allocates
/// afterwards.
pub(super) struct Expression {
    members: Vec<[NoteExpression; CHANNELS]>,
    /// Which tracks had a member channel moved by the song.
    song_members: Vec<bool>,
    wheels: Vec<Wheels>,
}

impl Expression {
    pub fn new() -> Self {
        Self {
            members: vec![[NoteExpression::default(); CHANNELS]; MAX_TRACKS],
            song_members: vec![false; MAX_TRACKS],
            wheels: vec![Wheels::default(); MAX_TRACKS],
        }
    }

    pub fn wheels(&self, track: u16) -> Wheels {
        self.wheels
            .get(usize::from(track))
            .copied()
            .unwrap_or_default()
    }

    /// The expression of member channel `chan` of `track`; none for the track's own (0).
    pub fn of(&self, track: u16, chan: u8) -> NoteExpression {
        if chan == 0 {
            return NoteExpression::default();
        }
        self.members
            .get(usize::from(track))
            .and_then(|t| t.get(usize::from(chan)))
            .copied()
            .unwrap_or_default()
    }

    /// Takes a controller of a member channel; the channel's new expression when it is one of
    /// the three that belong to a note.
    fn member(
        &mut self,
        track: usize,
        chan: u8,
        number: u8,
        value: u16,
        song: bool,
    ) -> Option<NoteExpression> {
        let e = self.members.get_mut(track)?.get_mut(usize::from(chan))?;
        match number {
            PITCH_BEND_CONTROL => {
                let v = f32::from(value.min(16_383));
                e.bend = (v - 8192.0) / 8192.0 * MEMBER_RANGE;
            }
            PRESSURE => e.pressure = f32::from(value.min(127)) / 127.0,
            TIMBRE => e.timbre = ((f32::from(value.min(127)) - 64.0) / 63.0).clamp(-1.0, 1.0),
            _ => return None,
        }
        let e = *e;
        if let Some(moved) = self.song_members.get_mut(track) {
            *moved |= song;
        }
        Some(e)
    }

    /// The song stopped or jumped: what its controllers moved goes back.
    pub fn reset_song(&mut self) {
        for (t, moved) in self.song_members.iter_mut().enumerate() {
            if std::mem::take(moved) {
                if let Some(channels) = self.members.get_mut(t) {
                    *channels = [NoteExpression::default(); CHANNELS];
                }
            }
        }
        for w in self.wheels.iter_mut().filter(|w| w.song) {
            *w = Wheels::default();
        }
    }
}

impl EngineCore {
    /// A controller for a track that plays in the engine, from the song or played live.
    pub(super) fn internal_control(&mut self, c: ControlEvent, song: bool) {
        let track = usize::from(c.track);
        if track >= MAX_TRACKS {
            return;
        }
        let low = (c.value & 0x0f) as u8;
        match c.number {
            NOTE_OUT_CHANNEL => {
                if let Some(chan) = self
                    .ext_note_chan
                    .get_mut(track)
                    .and_then(|t| t.get_mut(usize::from(c.value >> 8)))
                {
                    *chan = low;
                }
                return;
            }
            CONTROL_OUT_CHANNEL => {
                if let Some(chan) = self.ext_control_chan.get_mut(track) {
                    *chan = low;
                }
                return;
            }
            _ => {}
        }
        if let Some((parent, pad)) = self.pad_target(c.track) {
            if let Some(Some(player)) = self.sf.get_mut(parent) {
                player.pad_control(pad, c.number, c.value, song);
            }
            return;
        }
        let for_next_note = matches!(c.number, ARTICULATION_CONTROL | CHANNEL_CONTROL);
        let chan = if for_next_note {
            0
        } else {
            self.ext_control_chan
                .get_mut(track)
                .map_or(0, std::mem::take)
        };
        if chan != 0 {
            if let Some(e) = self.expression.member(track, chan, c.number, c.value, song) {
                if let Some(Some(player)) = self.sf.get_mut(track) {
                    for n in self
                        .sf_notes
                        .iter()
                        .filter(|n| n.active && n.track == c.track && n.chan == chan)
                    {
                        player.express(n.pitch, chan, e);
                    }
                }
                return;
            }
        }
        if let Some(Some(player)) = self.sf.get_mut(track) {
            if song {
                player.song_control(c.number, c.value);
            } else {
                player.control(c.number, c.value);
            }
        } else if let Some(w) = self.expression.wheels.get_mut(track) {
            w.take(c.number, c.value);
            w.song |= song;
        }
    }

    /// The member channel announced for the note of `pitch` that is about to start.
    pub(super) fn take_note_channel(&mut self, track: u16, pitch: u8) -> u8 {
        self.ext_note_chan
            .get_mut(usize::from(track))
            .and_then(|t| t.get_mut(usize::from(pitch)))
            .map_or(0, std::mem::take)
    }
}
