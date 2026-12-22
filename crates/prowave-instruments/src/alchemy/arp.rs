//! The arpeggiator: plays the held keys one after another on the beat.

const MAX_HELD: usize = 16;

pub struct Arp {
    held: [u8; MAX_HELD],
    count: usize,
    step: usize,
    /// The last step of the beat grid played.
    last: i64,
    /// Beats counted when the transport is stopped.
    free: f64,
    playing: Option<u8>,
}

/// What the arpeggiator asks for.
#[derive(Debug, PartialEq, Eq)]
pub enum Act {
    Start(u8),
    Stop(u8),
}

/// How it plays.
#[derive(Clone, Copy)]
pub struct Style {
    pub mode: usize,
    pub octaves: usize,
    /// Beats of one step.
    pub beats: f64,
    /// Part of the step the note sounds.
    pub gate: f64,
}

impl Arp {
    pub fn new() -> Self {
        Self {
            held: [0; MAX_HELD],
            count: 0,
            step: 0,
            last: i64::MIN,
            free: 0.0,
            playing: None,
        }
    }

    pub fn add(&mut self, pitch: u8) {
        if self.count == 0 {
            self.step = 0;
            self.free = 0.0;
            self.last = i64::MIN;
        }
        if !self.held[..self.count].contains(&pitch) && self.count < MAX_HELD {
            self.held[self.count] = pitch;
            self.count += 1;
        }
    }

    pub fn remove(&mut self, pitch: u8) {
        if let Some(at) = self.held[..self.count].iter().position(|&p| p == pitch) {
            self.held.copy_within(at + 1..self.count, at);
            self.count -= 1;
        }
    }

    pub fn clear(&mut self) {
        self.count = 0;
    }

    /// The note of step `i` of the pattern.
    fn note(&self, i: usize, style: &Style, random: u32) -> u8 {
        let mut sorted = self.held;
        if style.mode != 4 {
            sorted[..self.count].sort_unstable();
        }
        let n = self.count * style.octaves.clamp(1, 4);
        let at = match style.mode {
            1 => n - 1 - i % n,
            2 => {
                let cycle = (2 * n).saturating_sub(2).max(1);
                let k = i % cycle;
                if k < n {
                    k
                } else {
                    cycle - k
                }
            }
            3 => random as usize % n,
            _ => i % n,
        };
        let pitch = u16::from(sorted[at % self.count]) + 12 * (at / self.count) as u16;
        pitch.min(127) as u8
    }

    /// Moves on to the transport position `beat` (or counts its own beats when stopped, at
    /// `beat_step` per call) and says what starts or stops now.
    pub fn tick(
        &mut self,
        playing: bool,
        beat: f64,
        beat_step: f64,
        style: &Style,
        random: u32,
    ) -> [Option<Act>; 2] {
        let mut acts = [None, None];
        if self.count == 0 {
            if let Some(p) = self.playing.take() {
                acts[0] = Some(Act::Stop(p));
            }
            return acts;
        }
        let at = if playing { beat } else { self.free };
        self.free += beat_step;
        let pos = at / style.beats.max(1e-3);
        let index = pos.floor() as i64;
        if index != self.last {
            self.last = index;
            if let Some(p) = self.playing.take() {
                acts[0] = Some(Act::Stop(p));
            }
            let note = self.note(self.step, style, random);
            self.step = self.step.wrapping_add(1);
            self.playing = Some(note);
            acts[1] = Some(Act::Start(note));
        } else if pos - pos.floor() >= style.gate && style.gate < 1.0 {
            if let Some(p) = self.playing.take() {
                acts[0] = Some(Act::Stop(p));
            }
        }
        acts
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn notes(mode: usize, octaves: usize) -> Vec<u8> {
        let mut a = Arp::new();
        for p in [64, 60, 67] {
            a.add(p);
        }
        let style = Style {
            mode,
            octaves,
            beats: 0.25,
            gate: 0.5,
        };
        let mut out = Vec::new();
        let mut beat = 0.0;
        while out.len() < 8 {
            for act in a.tick(true, beat, 0.01, &style, 0).into_iter().flatten() {
                if let Act::Start(p) = act {
                    out.push(p);
                }
            }
            beat += 0.01;
        }
        out
    }

    #[test]
    fn up_down_and_as_played() {
        assert_eq!(notes(0, 1)[..6], [60, 64, 67, 60, 64, 67]);
        assert_eq!(notes(1, 1)[..4], [67, 64, 60, 67]);
        assert_eq!(notes(2, 1)[..6], [60, 64, 67, 64, 60, 64]);
        assert_eq!(notes(4, 1)[..4], [64, 60, 67, 64]);
        assert_eq!(notes(0, 2)[..6], [60, 64, 67, 72, 76, 79]);
    }
}
