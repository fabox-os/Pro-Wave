//! The colours of the Piano Roll's notes (Logic Pro: View > Note Color).
use crate::model::Note;
use crate::rgb::Rgb;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum NoteColor {
    #[default]
    Velocity,
    Pitch,
    Region,
    Channel,
    Articulation,
}

impl NoteColor {
    pub const ALL: [NoteColor; 5] = [
        Self::Velocity,
        Self::Pitch,
        Self::Region,
        Self::Channel,
        Self::Articulation,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Velocity => "Velocity",
            Self::Pitch => "Pitch",
            Self::Region => "Region Color",
            Self::Channel => "MIDI Channel",
            Self::Articulation => "Articulation",
        }
    }

    /// The colour of `note` in a region of colour `region`.
    pub fn of(self, note: &Note, region: Rgb) -> Rgb {
        match self {
            Self::Velocity => velocity_color(note.vel),
            Self::Pitch => hue(u32::from(note.pitch % 12) * 30),
            Self::Region => region,
            Self::Channel => hue(u32::from(note.chan) * 67),
            Self::Articulation if note.art == 0 => Rgb(0x9a, 0x9a, 0x9a),
            Self::Articulation => hue(u32::from(note.art - 1) * 53 + 200),
        }
    }
}

/// Logic's velocity colours for a note: green when soft, yellow, then red when hard.
pub(crate) fn velocity_color(vel: u8) -> Rgb {
    let t = (vel as f32 / 127.0).clamp(0.0, 1.0);
    let green = Rgb(60, 185, 70);
    let yellow = Rgb(232, 200, 40);
    let red = Rgb(216, 43, 40);
    if t < 0.5 {
        mix(green, yellow, t / 0.5)
    } else {
        mix(yellow, red, ((t - 0.5) / 0.37).min(1.0))
    }
}

/// `from` blended into `to`, `t` of the way, in gamma space.
fn mix(from: Rgb, to: Rgb, t: f32) -> Rgb {
    let channel = |a: u8, b: u8| ((1.0 - t) * f32::from(a) + t * f32::from(b) + 0.5) as u8;
    Rgb(
        channel(from.0, to.0),
        channel(from.1, to.1),
        channel(from.2, to.2),
    )
}

/// A strong colour of the hue `degrees` round the colour wheel.
fn hue(degrees: u32) -> Rgb {
    let h = (degrees % 360) as f32 / 60.0;
    let x = 1.0 - (h.rem_euclid(2.0) - 1.0).abs();
    let (r, g, b) = match h as u8 {
        0 => (1.0, x, 0.0),
        1 => (x, 1.0, 0.0),
        2 => (0.0, 1.0, x),
        3 => (0.0, x, 1.0),
        4 => (x, 0.0, 1.0),
        _ => (1.0, 0.0, x),
    };
    let channel = |v: f32| (60.0 + v * 165.0) as u8;
    Rgb(channel(r), channel(g), channel(b))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_mode_colours_by_its_own_property() {
        let n = |pitch, vel, chan, art| Note {
            pitch,
            vel,
            chan,
            art,
            ..Note::default()
        };
        let base = n(60, 100, 0, 0);
        let region = Rgb(10, 20, 30);
        for mode in NoteColor::ALL {
            let other = match mode {
                NoteColor::Velocity => n(60, 10, 0, 0),
                NoteColor::Pitch => n(61, 100, 0, 0),
                NoteColor::Channel => n(60, 100, 3, 0),
                NoteColor::Articulation => n(60, 100, 0, 2),
                NoteColor::Region => continue,
            };
            assert_ne!(mode.of(&base, region), mode.of(&other, region), "{mode:?}");
        }
        assert_eq!(NoteColor::Region.of(&base, region), region);
    }
}
