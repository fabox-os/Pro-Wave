//! MIDI Polyphonic Expression (MPE): a manager channel for what is common to all notes and
//! member channels, one note each, whose pitch bend, pressure and controller 74 ("timbre")
//! belong to that note alone.

use crate::message::Message;

/// The controller of the third MPE dimension ("timbre", "slide").
pub const TIMBRE: u8 = 74;
/// The registered parameter of the MPE Configuration Message.
pub const MPE_RPN: (u8, u8) = (0, 6);
/// Pitch bend range of a member channel when nothing else is said, in semitones.
pub const MEMBER_BEND_RANGE: f32 = 48.0;

/// An MPE zone: the lower one is managed by channel 1 (0 here), the upper one by channel 16.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Zone {
    pub upper: bool,
    /// Member channels, 1-15.
    pub members: u8,
}

impl Zone {
    pub fn manager(self) -> u8 {
        if self.upper {
            15
        } else {
            0
        }
    }

    pub fn is_member(self, chan: u8) -> bool {
        if self.upper {
            chan < 15 && chan >= 15 - self.members.min(15)
        } else {
            chan >= 1 && chan <= self.members.min(15)
        }
    }

    /// The member channels, in the order notes take them.
    pub fn member_channels(self) -> Vec<u8> {
        (0..16).filter(|&c| self.is_member(c)).collect()
    }

    /// The messages of the MPE Configuration Message that sets this zone up.
    pub fn configuration(self) -> [Message; 3] {
        let chan = self.manager();
        let cc = |number, value| Message::Control {
            chan,
            number,
            value,
        };
        [
            cc(101, MPE_RPN.0),
            cc(100, MPE_RPN.1),
            cc(6, self.members.min(15)),
        ]
    }
}

/// Watches the controller messages of a stream for MPE Configuration Messages.
#[derive(Default)]
pub struct Detector {
    /// The registered parameter selected on channels 1 and 16, as (MSB, LSB).
    selected: [(u8, u8); 2],
}

impl Detector {
    /// The zone a controller change sets up, if it completes a configuration message.
    pub fn control(&mut self, chan: u8, number: u8, value: u8) -> Option<Zone> {
        let slot = match chan {
            0 => 0,
            15 => 1,
            _ => return None,
        };
        let selected = &mut self.selected[slot];
        match number {
            101 => *selected = (value, 127),
            100 => selected.1 = value,
            99 | 98 => *selected = (127, 127),
            6 if *selected == MPE_RPN => {
                return Some(Zone {
                    upper: chan == 15,
                    members: value.min(15),
                });
            }
            _ => {}
        }
        None
    }
}

/// Gives each of a set of notes (start, end) a member channel: the free channel that has been
/// free longest, or, when all are busy, the one whose note started first. Returns the channel
/// of each note, in the order given.
pub fn assign_channels(zone: Zone, notes: &[(u64, u64)]) -> Vec<u8> {
    let channels = zone.member_channels();
    if channels.is_empty() {
        return vec![zone.manager(); notes.len()];
    }
    // For each channel: when its note ends and when it started.
    let mut busy: Vec<(u64, u64)> = vec![(0, 0); channels.len()];
    let mut order: Vec<usize> = (0..notes.len()).collect();
    order.sort_by_key(|&i| notes[i].0);
    let mut out = vec![zone.manager(); notes.len()];
    for i in order {
        let (start, end) = notes[i];
        let free = (0..channels.len())
            .filter(|&c| busy[c].0 <= start)
            .min_by_key(|&c| busy[c].0);
        let c = free.unwrap_or_else(|| {
            (0..channels.len())
                .min_by_key(|&c| busy[c].1)
                .unwrap_or_default()
        });
        busy[c] = (end.max(start), start);
        out[i] = channels[c];
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOWER: Zone = Zone {
        upper: false,
        members: 3,
    };

    #[test]
    fn the_configuration_message_is_found_on_the_manager_channel() {
        for zone in [
            LOWER,
            Zone {
                upper: true,
                members: 7,
            },
        ] {
            let mut d = Detector::default();
            let mut found = None;
            for m in zone.configuration() {
                let Message::Control {
                    chan,
                    number,
                    value,
                } = m
                else {
                    panic!("controllers only");
                };
                found = d.control(chan, number, value);
            }
            assert_eq!(found, Some(zone));
        }
        let mut d = Detector::default();
        // Another parameter, or the right one on a member channel, is not MPE.
        assert_eq!(d.control(0, 101, 0), None);
        assert_eq!(d.control(0, 100, 0), None);
        assert_eq!(d.control(0, 6, 12), None, "pitch bend range");
        assert_eq!(d.control(2, 6, 12), None);
        assert_eq!(LOWER.member_channels(), [1, 2, 3]);
        let upper = Zone {
            upper: true,
            members: 2,
        };
        assert_eq!(upper.member_channels(), [13, 14]);
        assert_eq!(upper.manager(), 15);
    }

    #[test]
    fn overlapping_notes_get_channels_of_their_own() {
        let got = assign_channels(LOWER, &[(0, 10), (0, 10), (0, 10), (5, 8), (20, 30)]);
        assert_eq!(&got[..3], [1, 2, 3]);
        // All busy: the oldest channel is taken again.
        assert_eq!(got[3], 1);
        // Later the longest-free channel comes first.
        assert_eq!(got[4], 1);
    }
}
