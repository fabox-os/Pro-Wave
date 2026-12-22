//! The chords of the Chord track: what a chord is, how it is written and read, and what it
//! plays. The track itself is drawn and edited in `chord_track.rs`.
//!
//! A chord starts at a beat (quarter notes from the start of the song) and lasts `len` beats.
//! Chords never overlap; between two there may be a gap with no chord.
use crate::model::{Note, Project, TrackKind};

/// The most chords a project keeps.
pub const MAX_CHORDS: usize = 4096;
/// The shortest a chord may be, in quarter notes.
pub const MIN_LEN: f64 = 0.25;

/// The kinds of chord that can be chosen.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Quality {
    Major,
    Minor,
    Diminished,
    Augmented,
    Sus2,
    Sus4,
    Power,
    Sixth,
    MinorSixth,
    Seventh,
    MajorSeventh,
    MinorSeventh,
    MinorMajorSeventh,
    DiminishedSeventh,
    HalfDiminished,
    AugmentedSeventh,
    AddNine,
    Ninth,
    MajorNinth,
    MinorNinth,
    Eleventh,
    MinorEleventh,
    Thirteenth,
}

impl Quality {
    pub const ALL: [Quality; 23] = [
        Quality::Major,
        Quality::Minor,
        Quality::Diminished,
        Quality::Augmented,
        Quality::Sus2,
        Quality::Sus4,
        Quality::Power,
        Quality::Sixth,
        Quality::MinorSixth,
        Quality::Seventh,
        Quality::MajorSeventh,
        Quality::MinorSeventh,
        Quality::MinorMajorSeventh,
        Quality::DiminishedSeventh,
        Quality::HalfDiminished,
        Quality::AugmentedSeventh,
        Quality::AddNine,
        Quality::Ninth,
        Quality::MajorNinth,
        Quality::MinorNinth,
        Quality::Eleventh,
        Quality::MinorEleventh,
        Quality::Thirteenth,
    ];

    /// What follows the root in a chord's name ("" for a major chord). The project file stores
    /// a quality under this text.
    pub fn suffix(self) -> &'static str {
        match self {
            Quality::Major => "",
            Quality::Minor => "m",
            Quality::Diminished => "dim",
            Quality::Augmented => "aug",
            Quality::Sus2 => "sus2",
            Quality::Sus4 => "sus4",
            Quality::Power => "5",
            Quality::Sixth => "6",
            Quality::MinorSixth => "m6",
            Quality::Seventh => "7",
            Quality::MajorSeventh => "maj7",
            Quality::MinorSeventh => "m7",
            Quality::MinorMajorSeventh => "mMaj7",
            Quality::DiminishedSeventh => "dim7",
            Quality::HalfDiminished => "m7b5",
            Quality::AugmentedSeventh => "aug7",
            Quality::AddNine => "add9",
            Quality::Ninth => "9",
            Quality::MajorNinth => "maj9",
            Quality::MinorNinth => "m9",
            Quality::Eleventh => "11",
            Quality::MinorEleventh => "m11",
            Quality::Thirteenth => "13",
        }
    }

    /// The quality written `text`, with the common other spellings.
    pub fn from_suffix(text: &str) -> Option<Quality> {
        let text = match text {
            "maj" | "M" => "",
            "min" | "-" => "m",
            "o" | "°" => "dim",
            "+" => "aug",
            "sus" => "sus4",
            "M7" | "Δ" | "Δ7" => "maj7",
            "min7" | "-7" => "m7",
            "o7" | "°7" => "dim7",
            "ø" | "ø7" | "min7b5" => "m7b5",
            "+7" | "7#5" => "aug7",
            "mM7" | "mmaj7" => "mMaj7",
            "M9" => "maj9",
            "min9" => "m9",
            other => other,
        };
        Quality::ALL.into_iter().find(|q| q.suffix() == text)
    }

    /// Semitones above the root of the notes of the chord, lowest first.
    pub fn intervals(self) -> &'static [u8] {
        match self {
            Quality::Major => &[0, 4, 7],
            Quality::Minor => &[0, 3, 7],
            Quality::Diminished => &[0, 3, 6],
            Quality::Augmented => &[0, 4, 8],
            Quality::Sus2 => &[0, 2, 7],
            Quality::Sus4 => &[0, 5, 7],
            Quality::Power => &[0, 7],
            Quality::Sixth => &[0, 4, 7, 9],
            Quality::MinorSixth => &[0, 3, 7, 9],
            Quality::Seventh => &[0, 4, 7, 10],
            Quality::MajorSeventh => &[0, 4, 7, 11],
            Quality::MinorSeventh => &[0, 3, 7, 10],
            Quality::MinorMajorSeventh => &[0, 3, 7, 11],
            Quality::DiminishedSeventh => &[0, 3, 6, 9],
            Quality::HalfDiminished => &[0, 3, 6, 10],
            Quality::AugmentedSeventh => &[0, 4, 8, 10],
            Quality::AddNine => &[0, 4, 7, 14],
            Quality::Ninth => &[0, 4, 7, 10, 14],
            Quality::MajorNinth => &[0, 4, 7, 11, 14],
            Quality::MinorNinth => &[0, 3, 7, 10, 14],
            Quality::Eleventh => &[0, 4, 7, 10, 14, 17],
            Quality::MinorEleventh => &[0, 3, 7, 10, 14, 17],
            Quality::Thirteenth => &[0, 4, 7, 10, 14, 21],
        }
    }
}

const SHARPS: [&str; 12] = [
    "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
];
const FLATS: [&str; 12] = [
    "C", "Db", "D", "Eb", "E", "F", "Gb", "G", "Ab", "A", "Bb", "B",
];

/// The name of pitch class `pc` (0 = C), with a flat or a sharp.
pub fn note_name(pc: u8, flats: bool) -> &'static str {
    let names = if flats { &FLATS } else { &SHARPS };
    names[usize::from(pc % 12)]
}

/// The pitch class of a note name at the start of `text` and what follows it.
fn read_note(text: &str) -> Option<(u8, &str)> {
    let mut chars = text.chars();
    let letter = match chars.next()?.to_ascii_uppercase() {
        'C' => 0,
        'D' => 2,
        'E' => 4,
        'F' => 5,
        'G' => 7,
        'A' => 9,
        'B' => 11,
        _ => return None,
    };
    let rest = chars.as_str();
    Some(match rest.chars().next() {
        Some(c @ ('#' | '♯')) => ((letter + 1) % 12, &rest[c.len_utf8()..]),
        Some(c @ ('b' | '♭')) => ((letter + 11) % 12, &rest[c.len_utf8()..]),
        _ => (letter, rest),
    })
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Chord {
    /// Where it starts, in quarter notes from the start of the song.
    pub beat: f64,
    /// How long it lasts, in quarter notes.
    pub len: f64,
    /// Pitch class of the root, 0 = C.
    pub root: u8,
    pub quality: Quality,
    /// Pitch class of another note in the bass, as in C/E.
    pub bass: Option<u8>,
}

impl Chord {
    pub fn end(&self) -> f64 {
        self.beat + self.len
    }

    /// "Am7", "C/E"…
    pub fn name(&self, flats: bool) -> String {
        let mut out = note_name(self.root, flats).to_string();
        out.push_str(self.quality.suffix());
        if let Some(bass) = self.bass {
            out.push('/');
            out.push_str(note_name(bass, flats));
        }
        out
    }

    /// The chord written `text` ("c#m7/g#"), at `beat` for `len` quarter notes.
    pub fn parse(text: &str, beat: f64, len: f64) -> Option<Chord> {
        let text = text.trim();
        let (root, rest) = read_note(text)?;
        let (kind, bass) = match rest.split_once('/') {
            Some((kind, bass)) => {
                let (pc, after) = read_note(bass.trim())?;
                if !after.is_empty() {
                    return None;
                }
                (kind, Some(pc))
            }
            None => (rest, None),
        };
        Some(Chord {
            beat,
            len,
            root,
            quality: Quality::from_suffix(kind.trim())?,
            bass: bass.filter(|b| *b != root),
        })
    }

    /// The MIDI notes a keyboard plays for the chord: the bass note below, the chord from the
    /// octave around middle C.
    pub fn pitches(&self) -> Vec<u8> {
        let root = self.root % 12;
        let base = if root <= 6 { 60 + root } else { 48 + root };
        let mut out = vec![36 + self.bass.unwrap_or(root) % 12];
        out.extend(self.quality.intervals().iter().map(|i| base + i));
        out
    }
}

/// The tonic chord of a key such as "Cmaj" or "Ebmin" (C major when it is not one).
pub fn tonic(key: &str) -> (u8, Quality) {
    let quality = if key.ends_with("min") {
        Quality::Minor
    } else {
        Quality::Major
    };
    (read_note(key).map_or(0, |(pc, _)| pc), quality)
}

impl Project {
    /// Whether chords and notes of this project are spelled with flats.
    pub fn spells_flats(&self) -> bool {
        crate::score::fifths(self.key) < 0
    }

    /// The chord that sounds at `beat`.
    pub fn chord_at(&self, beat: f64) -> Option<usize> {
        self.chords
            .iter()
            .position(|c| c.beat <= beat + 1e-6 && beat < c.end() - 1e-6)
    }

    /// Adds the key's tonic chord at `beat`, one bar long or up to the next chord. Returns its
    /// index, or the index of the chord already there.
    pub fn add_chord(&mut self, beat: f64) -> Option<usize> {
        let beat = beat.max(0.0);
        if let Some(i) = self.chord_at(beat) {
            return Some(i);
        }
        if self.chords.len() >= MAX_CHORDS {
            return None;
        }
        let next = self
            .chords
            .iter()
            .map(|c| c.beat)
            .filter(|b| *b > beat + 1e-6)
            .fold(f64::INFINITY, f64::min);
        let len = self.bar_len_at(beat).min(next - beat);
        if len < MIN_LEN {
            return None;
        }
        let (root, quality) = tonic(self.key);
        let i = self.chords.partition_point(|c| c.beat < beat);
        self.chords.insert(
            i,
            Chord {
                beat,
                len,
                root,
                quality,
                bass: None,
            },
        );
        Some(i)
    }

    /// Makes room for chord `i` where it now is: a chord it covers goes, one it overlaps is
    /// cut short. Returns where chord `i` ends up in the list.
    pub fn settle_chord(&mut self, i: usize) -> usize {
        let Some(&moved) = self.chords.get(i) else {
            return 0;
        };
        self.chords.remove(i);
        self.chords.retain_mut(|c| {
            if c.beat >= moved.beat - 1e-6 && c.beat < moved.end() - 1e-6 {
                let end = c.end();
                c.beat = moved.end();
                c.len = end - c.beat;
            } else if c.beat < moved.beat && c.end() > moved.beat {
                c.len = moved.beat - c.beat;
            }
            c.len >= MIN_LEN
        });
        let at = self.chords.partition_point(|c| c.beat < moved.beat);
        self.chords.insert(at, moved);
        at
    }

    /// Sorts the chords and drops what cannot be: bad positions, overlaps, too many.
    pub fn tidy_chords(&mut self) {
        self.chords
            .retain(|c| c.beat.is_finite() && c.beat >= 0.0 && c.len.is_finite());
        self.chords.sort_by(|a, b| a.beat.total_cmp(&b.beat));
        let mut end = 0.0;
        self.chords.retain_mut(|c| {
            if c.beat < end {
                c.len -= end - c.beat;
                c.beat = end;
            }
            let keep = c.len >= MIN_LEN;
            if keep {
                end = c.end();
            }
            keep
        });
        self.chords.truncate(MAX_CHORDS);
    }
}

/// Whether the chords can be written as a region on track `ti`.
pub(crate) fn can_write_region(p: &Project, ti: usize) -> bool {
    !p.chords.is_empty()
        && p.tracks
            .get(ti)
            .is_some_and(|t| t.kind.has_regions() && t.kind != TrackKind::Audio)
}

/// Writes the chords as a MIDI region on track `ti`, from the bar of the first one to the end
/// of the last. Returns the region's index.
pub(crate) fn write_region(p: &mut Project, ti: usize) -> Option<usize> {
    if !can_write_region(p, ti) {
        return None;
    }
    let first = p.chords.first()?.beat;
    let end = p.chords.iter().map(Chord::end).fold(0.0, f64::max);
    let bar0 = p.beats_to_bar(first).floor();
    let start = p.bar_to_beats(bar0);
    let bars = p.beats_to_bar(end).ceil() - bar0;
    let notes: Vec<Note> = p
        .chords
        .iter()
        .flat_map(|c| {
            c.pitches().into_iter().map(|pitch| Note {
                start: (c.beat - start) as f32,
                len: c.len as f32,
                pitch,
                vel: 90,
                art: 0,
                chan: 0,
            })
        })
        .collect();
    let ri = p.add_midi_region(ti, bar0 as f32 + 1.0, bars.max(1.0) as f32)?;
    let region = &mut p.tracks[ti].regions[ri];
    region.name = "Chords".into();
    region.notes = notes;
    p.song_rev += 1;
    Some(ri)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn chords_are_written_and_read_back() {
        for quality in Quality::ALL {
            for (root, bass) in [(0, None), (6, Some(1)), (10, Some(5))] {
                let c = Chord {
                    beat: 0.0,
                    len: 4.0,
                    root,
                    quality,
                    bass,
                };
                for flats in [false, true] {
                    assert_eq!(Chord::parse(&c.name(flats), 0.0, 4.0), Some(c));
                }
                assert_eq!(Quality::from_suffix(quality.suffix()), Some(quality));
            }
        }
        let c = Chord::parse(" c#min7 / g# ", 1.0, 2.0).unwrap();
        assert_eq!(
            (c.root, c.quality, c.bass),
            (1, Quality::MinorSeventh, Some(8))
        );
        assert_eq!(c.name(true), "Dbm7/Ab");
        assert_eq!(c.name(false), "C#m7/G#");
        for bad in ["", "H", "Cfoo", "C/x", "C/Eb7"] {
            assert_eq!(Chord::parse(bad, 0.0, 4.0), None, "{bad}");
        }
    }

    #[test]
    fn a_chord_plays_its_bass_below_the_chord() {
        let c = Chord::parse("C/E", 0.0, 4.0).unwrap();
        assert_eq!(c.pitches(), vec![40, 60, 64, 67]);
        let a = Chord::parse("Am", 0.0, 4.0).unwrap();
        assert_eq!(a.pitches(), vec![45, 57, 60, 64]);
    }

    #[test]
    fn a_new_chord_is_the_tonic_of_the_key_for_one_bar() {
        let mut p = Project::empty();
        p.key = "Amin";
        let i = p.add_chord(8.0).unwrap();
        assert_eq!(p.chords[i].name(false), "Am");
        assert_eq!((p.chords[i].beat, p.chords[i].len), (8.0, 4.0));
        // Before it there is room for half a bar only.
        let j = p.add_chord(6.0).unwrap();
        assert_eq!((p.chords[j].beat, p.chords[j].len), (6.0, 2.0));
        assert_eq!(p.add_chord(9.0), Some(1), "the one already there");
        assert_eq!(p.chords.len(), 2);
    }

    #[test]
    fn a_moved_chord_cuts_or_replaces_the_ones_it_lands_on() {
        let mut p = Project::empty();
        for b in [0.0, 4.0, 8.0] {
            p.add_chord(b);
        }
        p.chords[2].root = 7;
        p.chords[2].beat = 2.0;
        let at = p.settle_chord(2);
        assert_eq!(at, 1);
        let spans: Vec<(f64, f64, u8)> = p.chords.iter().map(|c| (c.beat, c.len, c.root)).collect();
        assert_eq!(spans, vec![(0.0, 2.0, 0), (2.0, 4.0, 7), (6.0, 2.0, 0)]);
    }

    #[test]
    fn the_chords_become_a_midi_region_on_an_instrument_track() {
        let mut p = Project::empty();
        assert!(!can_write_region(&p, 0), "no chords yet");
        p.add_chord(4.0);
        p.add_chord(8.0);
        let ri = write_region(&mut p, 0).unwrap();
        let r = &p.tracks[0].regions[ri];
        assert_eq!((r.start_bar, r.len_bars), (2.0, 2.0));
        assert_eq!(r.notes.len(), 8, "bass and triad twice");
        assert_eq!(r.notes[4].start, 4.0);
    }
}
