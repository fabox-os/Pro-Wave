//! The keys and controllers played live, turned into what the engine is told. In MPE input a
//! member channel's bend, pressure and timbre belong to one note: they are announced with
//! their channel, as the song's are, so that they move that note alone.
use crate::piano_roll::Audition;
use crate::recorder::LiveNote;
use crate::recorder::MODULATION_WHEEL;
use crate::recorder::SUSTAIN;
use prowave_instruments::CONTROL_OUT_CHANNEL;
use prowave_instruments::NOTE_OUT_CHANNEL;
use prowave_instruments::PITCH_BEND;
use prowave_instruments::PRESSURE;

/// The controller MPE sends a finger's up-and-down movement as.
const TIMBRE: u8 = 74;

pub struct LiveKeys {
    pub track: u16,
    /// The track plays an external instrument, which gets notes on the track's channel.
    pub external: bool,
    pub mpe: bool,
    /// The channel of the message that is coming.
    channel: u8,
}

impl LiveKeys {
    pub fn new(track: usize, external: bool, mpe: bool) -> Self {
        Self {
            track: track.min(usize::from(u16::MAX)) as u16,
            external,
            mpe,
            channel: 0,
        }
    }

    fn control(&self, number: u8, value: u16) -> Audition {
        Audition::Control {
            track: self.track,
            number,
            value,
        }
    }

    /// Adds what `note` means for the engine.
    pub fn forward(&mut self, note: LiveNote, out: &mut Vec<Audition>) {
        if let LiveNote::Channel { val } = note {
            self.channel = val;
        }
        let member = if self.mpe { self.channel.min(15) } else { 0 };
        let (number, value) = match note {
            LiveNote::On { pitch, vel } => {
                if member != 0 && !self.external {
                    let value = u16::from(pitch) << 8 | u16::from(member);
                    out.push(self.control(NOTE_OUT_CHANNEL, value));
                }
                let track = self.track;
                out.push(Audition::On { pitch, vel, track });
                return;
            }
            LiveNote::Off { pitch } => {
                out.push(Audition::Off { pitch });
                return;
            }
            LiveNote::Zone { .. } => return,
            LiveNote::Channel { val } => (crate::model::NOTE_CHANNEL, u16::from(val)),
            LiveNote::Sustain { val } => (SUSTAIN, u16::from(val)),
            LiveNote::Bend { val } => (PITCH_BEND, val),
            LiveNote::Pressure { val } => (PRESSURE, u16::from(val)),
            LiveNote::Modulation { val } => (MODULATION_WHEEL, u16::from(val)),
            LiveNote::Control { number, val } => (number, u16::from(val)),
        };
        // The pedal and the channel itself are the whole instrument's.
        let shared = matches!(note, LiveNote::Sustain { .. } | LiveNote::Channel { .. });
        if member != 0 && !shared {
            // Only bend, pressure and timbre are one note's; the other controllers of a
            // member channel are not played to every note.
            if self.external || !matches!(number, PITCH_BEND | PRESSURE | TIMBRE) {
                return;
            }
            out.push(self.control(CONTROL_OUT_CHANNEL, u16::from(member)));
        }
        out.push(self.control(number, value));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The events as (controller number, value); note on is (0, pitch) and off (255, pitch).
    fn told(keys: &mut LiveKeys, notes: &[LiveNote]) -> Vec<(u8, u16)> {
        let mut out = Vec::new();
        for &n in notes {
            keys.forward(n, &mut out);
        }
        out.iter()
            .map(|a| match *a {
                Audition::On { pitch, .. } => (0, u16::from(pitch)),
                Audition::Off { pitch } => (255, u16::from(pitch)),
                Audition::Control { number, value, .. } => (number, value),
            })
            .collect()
    }

    #[test]
    fn a_member_channels_bend_is_announced_with_its_channel() {
        let played = [
            LiveNote::Channel { val: 2 },
            LiveNote::Bend { val: 9000 },
            LiveNote::On { pitch: 60, vel: 90 },
            LiveNote::Control { number: 74, val: 3 },
            LiveNote::Control { number: 11, val: 5 },
            LiveNote::Sustain { val: 127 },
            LiveNote::Off { pitch: 60 },
        ];
        let channel = crate::model::NOTE_CHANNEL;
        assert_eq!(
            told(&mut LiveKeys::new(0, false, true), &played),
            [
                (channel, 2),
                (CONTROL_OUT_CHANNEL, 2),
                (PITCH_BEND, 9000),
                (NOTE_OUT_CHANNEL, 60 << 8 | 2),
                (0, 60),
                (CONTROL_OUT_CHANNEL, 2),
                (74, 3),
                (SUSTAIN, 127),
                (255, 60),
            ]
        );
        // An external instrument takes the notes on the track's channel: a bend of one note
        // would bend them all there.
        assert_eq!(
            told(&mut LiveKeys::new(0, true, true), &played),
            [(channel, 2), (0, 60), (SUSTAIN, 127), (255, 60)]
        );
        // Without MPE every controller is the instrument's.
        let plain = told(&mut LiveKeys::new(0, false, false), &played);
        assert!(plain.contains(&(11, 5)) && plain.contains(&(PITCH_BEND, 9000)));
        assert!(!plain.iter().any(|(n, _)| *n == CONTROL_OUT_CHANNEL));
    }
}
