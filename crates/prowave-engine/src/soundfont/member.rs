//! Per-note expression (MPE) on a track's instrument. A note of a member channel carries its
//! own bend, pressure and timbre. A SoundFont has no per-note controls, so each member channel
//! plays on a synthesizer channel of its own, as MPE does on hardware, and only its bend is
//! heard. A hosted plug-in gets all three, on the member channel (see `plugin_instrument.rs`).

use super::{SfPlayer, DRUM_CHANNEL, PITCH_BEND_CONTROL};
use prowave_instruments::NoteExpression;
use rustysynth::Synthesizer;

/// The bend range of a member channel in semitones: the MPE default.
const MEMBER_RANGE: f32 = 48.0;
/// The bend range of the track's own channel in semitones: the General MIDI default.
const MASTER_RANGE: f32 = 2.0;

/// The bends the synthesizer's member channels are made of.
#[derive(Clone, Copy, Default)]
pub(super) struct Bends {
    /// The track's own wheel in semitones, which bends every member channel too.
    master: f32,
    member: [f32; 16],
}

/// The synthesizer channel of MPE member channel `chan` (1 to 15): channel 0 stays the
/// track's and channel 9 the drums', so the members share the fourteen others.
fn synth_channel(chan: u8) -> i32 {
    let m = i32::from(chan.clamp(1, 15) - 1) % 14;
    if m < 8 {
        m + 1
    } else {
        m + 2
    }
}

fn member_channels() -> impl Iterator<Item = i32> {
    (1..16).filter(|&c| c != DRUM_CHANNEL)
}

/// Gives the member channels the player's sound and the MPE bend range.
pub(super) fn prepare(synth: &mut Synthesizer, bank: u16, program: u8) {
    for c in member_channels() {
        if bank != 0 {
            synth.process_midi_message(c, 0xB0, 0, i32::from(bank.min(127)));
        }
        synth.process_midi_message(c, 0xC0, i32::from(program), 0);
        // RPN 0, the pitch bend sensitivity.
        for (control, value) in [(101, 0), (100, 0), (6, MEMBER_RANGE as i32), (38, 0)] {
            synth.process_midi_message(c, 0xB0, control, value);
        }
    }
}

fn send_bend(synth: &mut Synthesizer, channel: i32, semitones: f32) {
    let v = (8192.0 + semitones / MEMBER_RANGE * 8192.0).round() as i32;
    let v = v.clamp(0, 16_383);
    synth.process_midi_message(channel, 0xE0, v & 0x7f, v >> 7);
}

impl SfPlayer {
    /// The synthesizer and channel of member `chan`, when this player is a SoundFont that
    /// gives it one (drums stay on their channel).
    fn member_synth(&mut self, chan: u8) -> Option<(&mut Synthesizer, i32, &mut Bends)> {
        if chan == 0 || self.channel == DRUM_CHANNEL {
            return None;
        }
        let synth = self.synth.as_mut()?;
        Some((synth, synth_channel(chan), &mut self.bends))
    }

    /// [`SfPlayer::note_on`] for a note of MPE member channel `chan` with its expression.
    pub fn note_on_member(&mut self, pitch: u8, vel: u8, chan: u8, e: NoteExpression) {
        if let Some((synth, c, bends)) = self.member_synth(chan) {
            bends.member[c as usize] = e.bend;
            send_bend(synth, c, e.bend + bends.master);
            synth.note_on(c, i32::from(pitch.min(127)), i32::from(vel.clamp(1, 127)));
            return;
        }
        if let Some(h) = self.hosted.as_mut() {
            h.note_on_member(pitch, vel, chan, e);
            return;
        }
        self.note_on(pitch, vel);
        self.express(pitch, chan, e);
    }

    /// Releases a note started with [`SfPlayer::note_on_member`].
    pub fn note_off_member(&mut self, pitch: u8, chan: u8) {
        match self.member_synth(chan) {
            Some((synth, c, _)) => synth.note_off(c, i32::from(pitch.min(127))),
            None => match self.hosted.as_mut() {
                Some(h) => h.note_off_member(pitch, chan),
                None => self.note_off(pitch),
            },
        }
    }

    /// New expression for the sounding note `pitch` of member channel `chan`. Allocation free.
    pub fn express(&mut self, pitch: u8, chan: u8, e: NoteExpression) {
        if let Some((synth, c, bends)) = self.member_synth(chan) {
            bends.member[c as usize] = e.bend;
            send_bend(synth, c, e.bend + bends.master);
            return;
        }
        if let Some(h) = self.hosted.as_mut() {
            h.express(chan, e);
        }
        if let Some(s) = self.sampler.as_mut() {
            s.express(pitch, e);
        }
        if let Some(p) = self.piano.as_mut() {
            p.express(pitch, e);
        }
        if let Some(d) = self.deep.as_mut() {
            d.express(pitch, e);
        }
        if let Some(i) = self.other.as_mut() {
            i.express(pitch, e);
        }
    }

    /// Passes a control of the track's own channel on to the SoundFont's member channels.
    pub(super) fn control_members(&mut self, number: u8, value: u16) {
        if self.channel == DRUM_CHANNEL {
            return;
        }
        let Some(synth) = self.synth.as_mut() else {
            return;
        };
        if number == PITCH_BEND_CONTROL {
            let v = f32::from(value.min(16_383));
            self.bends.master = (v - 8192.0) / 8192.0 * MASTER_RANGE;
            for c in member_channels() {
                send_bend(synth, c, self.bends.member[c as usize] + self.bends.master);
            }
        } else if number < 128 && !matches!(number, 6 | 38 | 98..=101) {
            // Not the RPN controls, which would change the members' bend range.
            for c in member_channels() {
                synth.process_midi_message(c, 0xB0, i32::from(number), i32::from(value.min(127)));
            }
        }
    }
}
