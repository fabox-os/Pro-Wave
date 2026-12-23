//! How notes are spelled on a staff: key signatures, staves and accidentals.
use crate::i18n::tr;

pub mod page;


#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Staff {
    Treble,
    Bass,
}

/// The keys the editor offers, with the number of sharps (positive) or flats (negative) each
/// has. A minor key has the signature of its relative major.
pub const KEYS: [(&str, i8); 30] = [
    ("Cmaj", 0),
    ("Gmaj", 1),
    ("Dmaj", 2),
    ("Amaj", 3),
    ("Emaj", 4),
    ("Bmaj", 5),
    ("F#maj", 6),
    ("C#maj", 7),
    ("Fmaj", -1),
    ("Bbmaj", -2),
    ("Ebmaj", -3),
    ("Abmaj", -4),
    ("Dbmaj", -5),
    ("Gbmaj", -6),
    ("Cbmaj", -7),
    ("Amin", 0),
    ("Emin", 1),
    ("Bmin", 2),
    ("F#min", 3),
    ("C#min", 4),
    ("G#min", 5),
    ("D#min", 6),
    ("A#min", 7),
    ("Dmin", -1),
    ("Gmin", -2),
    ("Cmin", -3),
    ("Fmin", -4),
    ("Bbmin", -5),
    ("Ebmin", -6),
    ("Abmin", -7),
];

/// Sharps (positive) or flats (negative) of the key named `key` ("Cmaj", "Ebmin"...).
pub fn fifths(key: &str) -> i8 {
    KEYS.iter().find(|(k, _)| *k == key).map_or(0, |(_, f)| *f)
}

/// How a key reads: "C major", "Eb minor"...
pub fn key_label(key: &str) -> String {
    let (root, mode) = key.split_at(key.len().saturating_sub(3));
    let mode = if mode == "min" {
        tr("minor")
    } else {
        tr("major")
    };
    format!("{root} {mode}")
}

/// The white keys (C = 0 ... B = 6) the sharps and flats of a key signature fall on.
pub const SHARP_ORDER: [usize; 7] = [3, 0, 4, 1, 5, 2, 6]; // F C G D A E B

pub const FLAT_ORDER: [usize; 7] = [6, 2, 5, 1, 4, 0, 3]; // B E A D G C F

/// The pitch classes of the white keys.
pub const NATURAL: [i32; 7] = [0, 2, 4, 5, 7, 9, 11];

/// How the key signature alters each letter C-B: +1, -1 or 0.
pub fn alterations(fifths: i8) -> [i8; 7] {
    let mut alt = [0i8; 7];
    let n = fifths.unsigned_abs().min(7) as usize;
    if fifths > 0 {
        SHARP_ORDER[..n].iter().for_each(|l| alt[*l] = 1);
    } else {
        FLAT_ORDER[..n].iter().for_each(|l| alt[*l] = -1);
    }
    alt
}

/// A note as it is written: the diatonic step (C of octave 0 is 0, so middle C is 35) and how
/// it is altered (-1 flat, 0 natural, +1 sharp).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spelling {
    pub step: i32,
    pub alter: i8,
}

/// How `pitch` is written in a key with `fifths` sharps or flats: the notes of the key as
/// themselves, the other black keys as sharps in a sharp key and flats in a flat key.
pub fn spell(pitch: u8, fifths: i8) -> Spelling {
    let alt = alterations(fifths);
    let pc = i32::from(pitch % 12);
    let pick = |letter: usize, alter: i8| {
        // The octave comes from the natural pitch of the letter (B# and Cb cross it).
        let natural = i32::from(pitch) - i32::from(alter);
        Spelling {
            step: natural.div_euclid(12) * 7 + letter as i32,
            alter,
        }
    };
    // 1. A note of the key.
    for letter in 0..7 {
        if (NATURAL[letter] + i32::from(alt[letter])).rem_euclid(12) == pc {
            return pick(letter, alt[letter]);
        }
    }
    // 2. A white key the signature alters.
    if let Some(letter) = NATURAL.iter().position(|n| *n == pc) {
        return pick(letter, 0);
    }
    // 3. Any other black key.
    let shift = if fifths >= 0 { 1 } else { -1 };
    let letter = NATURAL
        .iter()
        .position(|n| (*n + shift).rem_euclid(12) == pc)
        .unwrap_or(0);
    pick(letter, shift as i8)
}

/// The pitch of the line or space `step`, in a key with `fifths` sharps or flats.
pub fn pitch_in_key(step: i32, fifths: i8) -> u8 {
    let (octave, letter) = (step.div_euclid(7), step.rem_euclid(7) as usize);
    let alt = alterations(fifths)[letter];
    (octave * 12 + NATURAL[letter] + i32::from(alt)).clamp(0, 127) as u8
}

/// The white key on diatonic step `step`.
#[cfg(any(test, feature = "test-support"))]
pub fn pitch_of(step: i32) -> u8 {
    pitch_in_key(step, 0)
}

/// The diatonic step of a pitch in C major and whether it is a black key written as a sharp.
#[cfg(any(test, feature = "test-support"))]
pub fn diatonic(pitch: u8) -> (i32, bool) {
    let s = spell(pitch, 0);
    (s.step, s.alter != 0)
}

pub fn staff_of(pitch: u8) -> Staff {
    if pitch >= 60 {
        Staff::Treble
    } else {
        Staff::Bass
    }
}
