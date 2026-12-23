//! The scales Flex Pitch can put a voice on (Logic: the Scale Quantize of the Audio Track
//! Editor: a root and a scale).
use crate::i18n::tr;

/// The kind of scale.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Scale {
    #[default]
    Major,
    Minor,
    HarmonicMinor,
    MajorPentatonic,
    MinorPentatonic,
    Blues,
    Chromatic,
}

impl Scale {
    pub const ALL: [Scale; 7] = [
        Scale::Major,
        Scale::Minor,
        Scale::HarmonicMinor,
        Scale::MajorPentatonic,
        Scale::MinorPentatonic,
        Scale::Blues,
        Scale::Chromatic,
    ];

    /// The semitones above the root that are in the scale.
    fn steps(self) -> &'static [i32] {
        match self {
            Scale::Major => &[0, 2, 4, 5, 7, 9, 11],
            Scale::Minor => &[0, 2, 3, 5, 7, 8, 10],
            Scale::HarmonicMinor => &[0, 2, 3, 5, 7, 8, 11],
            Scale::MajorPentatonic => &[0, 2, 4, 7, 9],
            Scale::MinorPentatonic => &[0, 3, 5, 7, 10],
            Scale::Blues => &[0, 3, 5, 6, 7, 10],
            Scale::Chromatic => &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11],
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Scale::Major => tr("Major"),
            Scale::Minor => tr("Minor"),
            Scale::HarmonicMinor => tr("Harmonic Minor"),
            Scale::MajorPentatonic => tr("Major Pentatonic"),
            Scale::MinorPentatonic => tr("Minor Pentatonic"),
            Scale::Blues => tr("Blues"),
            Scale::Chromatic => tr("Chromatic"),
        }
    }

    /// The nearest MIDI note to `pitch` in this scale on `root` (0 is C); the lower one of two
    /// as near.
    pub fn nearest(self, root: u8, pitch: f32) -> f32 {
        let base = pitch.round() as i32;
        (-12..=12)
            .map(|d| base.saturating_add(d))
            .filter(|m| {
                self.steps()
                    .contains(&m.saturating_sub(i32::from(root)).rem_euclid(12))
            })
            .min_by(|a, b| {
                (*a as f32 - pitch)
                    .abs()
                    .total_cmp(&(*b as f32 - pitch).abs())
            })
            .unwrap_or(base) as f32
    }
}

/// The root (0 is C) and scale of a project key such as "Cmaj" or "Ebmin".
pub fn of_key(key: &str) -> (u8, Scale) {
    let (name, mode) = key.split_at(key.len().saturating_sub(3));
    let mut chars = name.chars();
    let natural = match chars.next() {
        Some('D') => 2,
        Some('E') => 4,
        Some('F') => 5,
        Some('G') => 7,
        Some('A') => 9,
        Some('B') => 11,
        _ => 0,
    };
    let root = match chars.next() {
        Some('#') => natural + 1,
        Some('b') => natural + 11,
        _ => natural,
    } % 12;
    let scale = if mode == "min" {
        Scale::Minor
    } else {
        Scale::Major
    };
    (root, scale)
}

/// The names of the roots, C first.
pub const ROOTS: [&str; 12] = [
    "C", "C#", "D", "Eb", "E", "F", "F#", "G", "Ab", "A", "Bb", "B",
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notes_go_to_the_nearest_note_of_the_scale() {
        assert_eq!(Scale::Major.nearest(0, 61.2), 62.0);
        assert_eq!(Scale::Major.nearest(0, 60.4), 60.0);
        assert_eq!(Scale::Minor.nearest(9, 68.0), 67.0, "G# in A minor");
        assert_eq!(Scale::HarmonicMinor.nearest(9, 68.1), 68.0);
        assert_eq!(Scale::MajorPentatonic.nearest(0, 65.2), 64.0);
        assert_eq!(Scale::MinorPentatonic.nearest(0, 62.0), 63.0);
        assert_eq!(Scale::Chromatic.nearest(3, 61.3), 61.0);
        assert_eq!(Scale::Blues.nearest(0, 66.0), 66.0);
        for scale in Scale::ALL {
            let _ = scale.nearest(11, f32::NAN);
            let _ = scale.nearest(0, 1e30);
        }
    }

    #[test]
    fn a_project_key_gives_its_root_and_scale() {
        assert_eq!(of_key("Cmaj"), (0, Scale::Major));
        assert_eq!(of_key("F#min"), (6, Scale::Minor));
        assert_eq!(of_key("Bbmaj"), (10, Scale::Major));
        assert_eq!(of_key("Cbmaj"), (11, Scale::Major));
        assert_eq!(of_key(""), (0, Scale::Major));
    }
}
