//! The articulation set: every articulation has an ID (its place in the list, from 1), a key
//! switch, a MIDI channel and a velocity range; the switching mode says which of them picks
//! the articulation of a note.

/// How many articulations a set holds at most.
pub const MAX_ARTICULATIONS: usize = 8;

/// What picks the articulation.
pub const SWITCHING: &[&str] = &["Key Switch", "Channel", "Velocity", "Fixed"];
pub const KEY_SWITCH: usize = 0;
pub const CHANNEL: usize = 1;
pub const VELOCITY: usize = 2;
pub const FIXED: usize = 3;

/// The triggers of each articulation.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Trigger {
    pub key: u8,
    /// MIDI channel from 1.
    pub channel: u8,
    /// The lowest velocity that picks it.
    pub from_velocity: u8,
}

#[derive(Clone, Copy, Debug)]
pub struct Set {
    pub mode: usize,
    pub count: usize,
    pub triggers: [Trigger; MAX_ARTICULATIONS],
}

impl Set {
    fn list(&self) -> &[Trigger] {
        &self.triggers[..self.count.min(MAX_ARTICULATIONS)]
    }

    /// The articulation (from 0) `pitch` switches to, in key switch mode.
    pub fn switched_by(&self, pitch: u8) -> Option<usize> {
        (self.mode == KEY_SWITCH)
            .then(|| self.list().iter().position(|t| t.key == pitch))
            .flatten()
    }

    /// The articulation of a new note of velocity `vel` on MIDI `channel` (from 1), when
    /// `switched` is the one last chosen by key switch or set by hand.
    pub fn pick(&self, switched: usize, channel: u8, vel: u8) -> usize {
        let fallback = switched.min(self.count.saturating_sub(1));
        match self.mode {
            CHANNEL => self
                .list()
                .iter()
                .position(|t| t.channel == channel)
                .unwrap_or(fallback),
            VELOCITY => self
                .list()
                .iter()
                .enumerate()
                .filter(|(_, t)| vel >= t.from_velocity)
                .max_by_key(|(_, t)| t.from_velocity)
                .map_or(fallback, |(i, _)| i),
            _ => fallback,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(mode: usize) -> Set {
        let mut triggers = [Trigger::default(); MAX_ARTICULATIONS];
        for (i, t) in triggers.iter_mut().enumerate().take(3) {
            *t = Trigger {
                key: 24 + i as u8,
                channel: i as u8 + 1,
                from_velocity: [1, 60, 100][i],
            };
        }
        Set {
            mode,
            count: 3,
            triggers,
        }
    }

    #[test]
    fn key_channel_and_velocity_each_pick_an_articulation() {
        assert_eq!(set(KEY_SWITCH).switched_by(25), Some(1));
        assert_eq!(set(KEY_SWITCH).switched_by(27), None);
        assert_eq!(set(CHANNEL).switched_by(25), None);
        assert_eq!(set(KEY_SWITCH).pick(2, 1, 10), 2);
        assert_eq!(set(CHANNEL).pick(0, 3, 10), 2);
        assert_eq!(set(CHANNEL).pick(1, 9, 10), 1, "unmapped channel");
        assert_eq!(set(VELOCITY).pick(0, 1, 59), 0);
        assert_eq!(set(VELOCITY).pick(0, 1, 60), 1);
        assert_eq!(set(VELOCITY).pick(0, 1, 127), 2);
        assert_eq!(set(FIXED).pick(1, 3, 127), 1);
    }
}
