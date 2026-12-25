//! Which voice plays which key: free voices first, then the oldest released one, then the
//! oldest; the sustain pedal holds released keys.

pub const MAX_VOICES: usize = 32;

#[derive(Clone, Copy, Default)]
struct Key {
    used: bool,
    pitch: u8,
    held: bool,
    sustained: bool,
    age: u32,
}

pub struct Keys {
    keys: [Key; MAX_VOICES],
    voices: usize,
    pedal: bool,
    clock: u32,
}

/// A set of voices, one bit each.
pub type Mask = u32;

pub fn each(mask: Mask) -> impl Iterator<Item = usize> {
    (0..MAX_VOICES).filter(move |i| mask & (1 << i) != 0)
}

impl Keys {
    pub fn new(voices: usize) -> Self {
        Self {
            keys: [Key::default(); MAX_VOICES],
            voices: voices.clamp(1, MAX_VOICES),
            pedal: false,
            clock: 0,
        }
    }

    /// The voice for a new note of `pitch`.
    pub fn press(&mut self, pitch: u8) -> usize {
        self.clock = self.clock.wrapping_add(1);
        let used = &self.keys[..self.voices];
        let pick = used
            .iter()
            .position(|k| k.used && k.pitch == pitch)
            .or_else(|| used.iter().position(|k| !k.used))
            .or_else(|| {
                used.iter()
                    .enumerate()
                    .filter(|(_, k)| !k.held && !k.sustained)
                    .min_by_key(|(_, k)| k.age)
                    .map(|(i, _)| i)
            })
            .or_else(|| {
                used.iter()
                    .enumerate()
                    .min_by_key(|(_, k)| k.age)
                    .map(|(i, _)| i)
            })
            .unwrap_or(0);
        self.keys[pick] = Key {
            used: true,
            pitch,
            held: true,
            sustained: false,
            age: self.clock,
        };
        pick
    }

    /// The voices to release now that the key of `pitch` is up.
    pub fn lift(&mut self, pitch: u8) -> Mask {
        let mut mask = 0;
        for (i, k) in self.keys.iter_mut().enumerate() {
            if k.used && k.held && k.pitch == pitch {
                k.held = false;
                if self.pedal {
                    k.sustained = true;
                } else {
                    mask |= 1 << i;
                }
            }
        }
        mask
    }

    /// Moves the sustain pedal; returns the voices to release when it comes up.
    pub fn pedal(&mut self, down: bool) -> Mask {
        self.pedal = down;
        let mut mask = 0;
        if !down {
            for (i, k) in self.keys.iter_mut().enumerate() {
                if std::mem::take(&mut k.sustained) {
                    mask |= 1 << i;
                }
            }
        }
        mask
    }

    /// Releases everything.
    pub fn clear(&mut self) -> Mask {
        let mut mask = 0;
        for (i, k) in self.keys.iter_mut().enumerate() {
            if k.used {
                k.held = false;
                k.sustained = false;
                mask |= 1 << i;
            }
        }
        self.pedal = false;
        mask
    }

    /// The voice has finished sounding.
    pub fn free(&mut self, voice: usize) {
        if let Some(k) = self.keys.get_mut(voice) {
            *k = Key::default();
        }
    }

    /// Whether any key is down.
    pub fn any_held(&self) -> bool {
        self.keys.iter().any(|k| k.used && k.held)
    }
}

/// The wheels, pedal and pressure of the keyboard playing an instrument.
#[derive(Clone, Copy, Default)]
pub struct Performance {
    /// Pitch bend, -1 to 1.
    pub bend: f32,
    /// Modulation wheel, 0 to 1.
    pub wheel: f32,
    /// Channel pressure, 0 to 1.
    pub pressure: f32,
}

impl Performance {
    /// Takes a live control; returns the new pedal state when the sustain pedal moved.
    pub fn take(&mut self, number: u8, value: u16) -> Option<bool> {
        let unit = f32::from(value.min(127)) / 127.0;
        match number {
            crate::PITCH_BEND => {
                self.bend = ((f32::from(value.min(16_383)) - 8192.0) / 8191.0).clamp(-1.0, 1.0);
            }
            crate::PRESSURE => self.pressure = unit,
            1 => self.wheel = unit,
            64 => return Some(value >= 64),
            _ => {}
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_oldest_released_voice_is_stolen_first() {
        let mut k = Keys::new(2);
        let a = k.press(60);
        let b = k.press(62);
        assert_ne!(a, b);
        assert_eq!(k.lift(62), 1 << b);
        assert_eq!(k.press(64), b);
        assert_eq!(k.press(65), a);
    }

    #[test]
    fn the_pedal_holds_released_keys_until_it_comes_up() {
        let mut k = Keys::new(4);
        k.pedal(true);
        let a = k.press(60);
        assert_eq!(k.lift(60), 0);
        assert_eq!(k.pedal(false), 1 << a);
    }
}
