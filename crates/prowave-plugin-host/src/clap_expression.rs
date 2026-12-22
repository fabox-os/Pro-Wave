//! Per-note expression for a CLAP plug-in: the bend, pressure and controller 74 of a member
//! channel (see `midi.rs`) become CLAP note expressions of the notes held on that channel.
//! A plug-in that takes MPE gets the MIDI as it is; one that takes only plain MIDI gets the
//! notes on channel 1 without them.

use crate::clap_events::{
    midi_event, note_expression, Event, Expression, DIALECT_CLAP, DIALECT_MPE,
};
use crate::midi::{MidiEvent, MEMBER_BEND_RANGE, TIMBRE};

/// The most notes of one channel an expression is told to (MPE has one note a channel).
const NOTES: usize = 4;

/// What one message becomes.
pub(crate) type Events = std::iter::Flatten<std::array::IntoIter<Option<Event>, NOTES>>;

/// What a member channel last said of its note.
#[derive(Clone, Copy)]
struct Channel {
    /// The keys held, one bit each.
    held: u128,
    /// In semitones.
    tuning: f64,
    pressure: f64,
    brightness: f64,
}

/// A channel nothing has moved.
const UNTOUCHED: Channel = Channel {
    held: 0,
    tuning: 0.0,
    pressure: 0.0,
    brightness: 0.5,
};

/// The member channels of one plug-in. Nothing in it allocates.
pub(crate) struct Voices([Channel; 16]);

impl Voices {
    pub(crate) fn new() -> Self {
        Self([UNTOUCHED; 16])
    }

    /// The plug-in was reset: no note sounds. The channels keep what they said, as the engine
    /// only says what changes.
    pub(crate) fn release_all(&mut self) {
        for channel in &mut self.0 {
            channel.held = 0;
        }
    }

    /// The events `message` is for a plug-in whose note port takes `dialects`.
    pub(crate) fn events(&mut self, message: &MidiEvent, dialects: u32) -> Events {
        let mut out = [None; NOTES];
        if dialects & DIALECT_CLAP == 0 {
            out[0] = if dialects & DIALECT_MPE != 0 {
                midi_event(message, dialects)
            } else {
                message.flattened().and_then(|m| midi_event(&m, dialects))
            };
        } else if message.channel() == 0 {
            out[0] = midi_event(message, dialects);
        } else {
            self.member(message, dialects, &mut out);
        }
        out.into_iter().flatten()
    }

    fn member(&mut self, message: &MidiEvent, dialects: u32, out: &mut [Option<Event>; NOTES]) {
        let number = message.channel();
        let channel = &mut self.0[usize::from(number)];
        let [_, a, b] = message.data;
        let key = a & 127;
        let expression =
            |what, key: u8, value| Some(note_expression(message.offset, what, number, key, value));
        if message.is_note_on() {
            channel.held |= 1 << key;
            out[0] = midi_event(message, dialects);
            // What the channel said before the note is the note's from its start.
            let now = [
                (Expression::Tuning, channel.tuning, UNTOUCHED.tuning),
                (Expression::Pressure, channel.pressure, UNTOUCHED.pressure),
                (
                    Expression::Brightness,
                    channel.brightness,
                    UNTOUCHED.brightness,
                ),
            ];
            let moved = now.into_iter().filter(|(_, value, rest)| value != rest);
            for (slot, (what, value, _)) in out[1..].iter_mut().zip(moved) {
                *slot = expression(what, key, value);
            }
            return;
        }
        if message.is_note_off() {
            channel.held &= !(1 << key);
        }
        if !message.is_expression() {
            out[0] = midi_event(message, dialects);
            return;
        }
        let (what, value) = match message.kind() {
            0xE0 => {
                let bend = f64::from(u16::from(a & 127) | (u16::from(b & 127) << 7));
                channel.tuning = (bend - 8192.0) / 8192.0 * MEMBER_BEND_RANGE;
                (Expression::Tuning, channel.tuning)
            }
            0xD0 => {
                channel.pressure = f64::from(a & 127) / 127.0;
                (Expression::Pressure, channel.pressure)
            }
            _ => {
                debug_assert_eq!(a, TIMBRE);
                channel.brightness = f64::from(b & 127) / 127.0;
                (Expression::Brightness, channel.brightness)
            }
        };
        let mut held = channel.held;
        for slot in out.iter_mut() {
            if held == 0 {
                break;
            }
            let key = held.trailing_zeros() as u8;
            held &= held - 1;
            *slot = expression(what, key, value);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clap_events::{describe, DIALECT_MIDI};

    fn all(voices: &mut Voices, messages: &[[u8; 3]], dialects: u32) -> Vec<(u16, i16, f64)> {
        messages
            .iter()
            .flat_map(|&m| voices.events(&MidiEvent::new(0, m), dialects))
            .map(|e| describe(&e))
            .collect()
    }

    const BEND_UP_AN_OCTAVE: [u8; 3] = [0xE2, 0, 80];

    #[test]
    fn a_member_channels_expression_belongs_to_its_notes() {
        let mut voices = Voices::new();
        // Kinds: 0 note on, 1 note off, 4 note expression; the third number is the velocity
        // or the value.
        let heard = all(
            &mut voices,
            &[BEND_UP_AN_OCTAVE, [0x92, 60, 127], [0xD2, 127, 0]],
            DIALECT_CLAP | DIALECT_MIDI,
        );
        assert_eq!(heard, [(0, 60, 1.0), (4, 60, 12.0), (4, 60, 1.0)]);
        let heard = all(&mut voices, &[[0x82, 60, 0], [0xD2, 0, 0]], DIALECT_CLAP);
        assert_eq!(heard, [(1, 60, 0.0)], "no note to press");
    }

    #[test]
    fn a_plug_in_without_note_expressions_gets_mpe_or_nothing_of_it() {
        let messages = [BEND_UP_AN_OCTAVE, [0x92, 60, 127]];
        // Kind 10 is MIDI: its first byte is the status.
        let mpe = all(&mut Voices::new(), &messages, DIALECT_MPE);
        assert_eq!(mpe, [(10, 0xE2, 0.0), (10, 0x92, 0.0)]);
        let midi = all(&mut Voices::new(), &messages, DIALECT_MIDI);
        assert_eq!(midi, [(10, 0x90, 0.0)]);
    }
}
