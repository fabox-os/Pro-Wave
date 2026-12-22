//! The Score editor (Logic Pro: Score): the notes of a MIDI region as notation on a grand
//! staff, treble from middle C up and bass below it, with the clefs, the key signature (the
//! project's key, picked at the top of the editor) and the time signature, accidentals that
//! hold to the end of the bar, rests, and notes that cross a bar line or have a length that is
//! not one note value tied together.
//!
//! The notation is a reading of the notes, not a second copy of them: starts and lengths are
//! rounded to sixteenths for the drawing only. The chords of the Chord track are named above
//! the staves. Chords, voices and beams are in `score_engrave`. Click on a staff to add a note
//! (a quarter note at the nearest eighth, spelled in the key), click a note to select it and
//! change its length (`score_edit`), right-click it to delete it.
mod draw;
mod lanes;
mod layout;
pub mod page;
mod pointer;
mod signs;
mod systems;
mod view;
use crate::i18n::tr;
pub(crate) use draw::{BASS_CLEF, TREBLE_CLEF};
use egui::Color32;
pub(crate) use lanes::{lane_notes, lanes};
pub use layout::*;
pub use view::{show, ScoreView};
pub(crate) use view::{PAGE_GAP, PAGE_H};

/// Distance between two staff lines, in points.
const SPACE: f32 = 9.0;
const HALF: f32 = SPACE / 2.0;
const INK: Color32 = Color32::from_rgb(0xe8, 0xe8, 0xe8);
const STAFF_INK: Color32 = Color32::from_rgb(0x9a, 0x9a, 0x9a);
const PAPER: Color32 = Color32::from_rgb(0x2b, 0x2b, 0x2b);
/// How far before its first beat a bar line is drawn.
const BAR_GAP: f32 = 13.0;
/// Width reserved at the left for the clefs.
const CLEF_W: f32 = 50.0;
/// The height of the strip with the key picker above the staves.
const STRIP_H: f32 = 26.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Staff {
    Treble,
    Bass,
}

// ------------------------------------------------------------------------- keys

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
const SHARP_ORDER: [usize; 7] = [3, 0, 4, 1, 5, 2, 6]; // F C G D A E B
const FLAT_ORDER: [usize; 7] = [6, 2, 5, 1, 4, 0, 3]; // B E A D G C F
/// The pitch classes of the white keys.
const NATURAL: [i32; 7] = [0, 2, 4, 5, 7, 9, 11];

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
#[cfg(test)]
pub fn pitch_of(step: i32) -> u8 {
    pitch_in_key(step, 0)
}

/// The diatonic step of a pitch in C major and whether it is a black key written as a sharp.
#[cfg(test)]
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

#[cfg(test)]
#[path = "score_pointer_tests.rs"]
mod pointer_tests;

#[cfg(test)]
mod tests {
    use super::view::Staves;
    use super::*;
    use super::{BAR_GAP, CLEF_W, SPACE, STRIP_H};
    use crate::model::{Note, Project};
    use crate::score_engrave::bottom_step;
    use crate::UiState;
    use egui::{pos2, vec2, Rect};

    fn n(start: f32, len: f32, pitch: u8) -> Note {
        Note {
            start,
            len,
            pitch,
            vel: 90,
            ..Default::default()
        }
    }

    fn notes_of(items: &[Item]) -> Vec<NoteItem> {
        items
            .iter()
            .filter_map(|i| match i {
                Item::Note(n) => Some(*n),
                _ => None,
            })
            .collect()
    }

    fn rests_of(items: &[Item], staff: Staff) -> Vec<(f32, f32)> {
        items
            .iter()
            .filter_map(|i| match i {
                Item::Rest(r) if r.staff == staff => Some((r.at, r.value)),
                _ => None,
            })
            .collect()
    }

    fn marks(items: &[Item]) -> Vec<Option<Accidental>> {
        notes_of(items).iter().map(|i| i.accidental).collect()
    }

    const FOUR_BARS: [f32; 5] = [0.0, 4.0, 8.0, 12.0, 16.0];

    #[test]
    fn pitches_sit_on_the_staff_where_music_writes_them() {
        assert_eq!(diatonic(60), (35, false));
        assert_eq!(diatonic(61), (35, true), "C sharp is a C with a sharp");
        assert_eq!(diatonic(62), (36, false));
        assert_eq!(diatonic(64), (37, false), "E4: bottom line of the treble");
        assert_eq!(
            diatonic(67),
            (39, false),
            "G4: the line the clef curls round"
        );
        assert_eq!(
            diatonic(53),
            (31, false),
            "F3: the F line of the bass staff"
        );
        assert_eq!(diatonic(43), (25, false), "G2: bottom line of the bass");
        for p in 0..128u8 {
            let (step, sharp) = diatonic(p);
            assert_eq!(pitch_of(step), if sharp { p - 1 } else { p }, "{p}");
        }
        assert_eq!((staff_of(60), staff_of(59)), (Staff::Treble, Staff::Bass));
    }

    #[test]
    fn notes_are_spelled_in_their_key() {
        let letter_alter = |p, f| {
            let s = spell(p, f);
            (s.step.rem_euclid(7), s.alter)
        };
        // Letters: C 0, D 1, E 2, F 3, G 4, A 5, B 6.
        assert_eq!(letter_alter(66, 1), (3, 1), "F sharp in G major");
        assert_eq!(letter_alter(65, 1), (3, 0), "F natural in G major");
        assert_eq!(letter_alter(70, -1), (6, -1), "B flat in F major");
        assert_eq!(letter_alter(70, 1), (5, 1), "A sharp in G major");
        assert_eq!(letter_alter(71, -7), (0, -1), "C flat in C flat major");
        // Every pitch reads back as itself in every key.
        for (_, f) in KEYS {
            for pitch in 12..=115u8 {
                let s = spell(pitch, f);
                let alt = alterations(f)[s.step.rem_euclid(7) as usize];
                let back = i32::from(pitch_in_key(s.step, f)) + i32::from(s.alter - alt);
                assert_eq!(back, i32::from(pitch), "{pitch} in {f}: {s:?}");
            }
        }
        assert_eq!(fifths("Ebmaj"), -3);
        assert_eq!(fifths("Amin"), 0);
        assert_eq!(fifths("nonsense"), 0);
        assert_eq!(key_label("Cmaj"), "C major");
        assert_eq!(key_label("F#min"), "F# minor");
    }

    #[test]
    fn key_signatures_alter_the_right_letters_and_sit_on_the_right_lines() {
        assert_eq!(alterations(0), [0; 7]);
        // C D E F G A B: G major sharpens F; D major F and C; F major flattens B.
        assert_eq!(alterations(1), [0, 0, 0, 1, 0, 0, 0]);
        assert_eq!(alterations(2), [1, 0, 0, 1, 0, 0, 0]);
        assert_eq!(alterations(-1), [0, 0, 0, 0, 0, 0, -1]);
        assert_eq!(alterations(7), [1; 7]);
        assert_eq!(alterations(-7), [-1; 7]);
        // The treble staff's sharps: F5 C5 G5; its flats: B4 E5 A4. The bass is 14 lower.
        assert_eq!(signature_steps(3, Staff::Treble), [45, 42, 46]);
        assert_eq!(signature_steps(-3, Staff::Treble), [41, 44, 40]);
        assert_eq!(signature_steps(3, Staff::Bass), [31, 28, 32]);
        assert!(signature_steps(0, Staff::Treble).is_empty());
        // None of them leaves the staff by more than a space.
        for f in -7..=7i8 {
            for staff in [Staff::Treble, Staff::Bass] {
                let b = bottom_step(staff);
                assert!(
                    signature_steps(f, staff)
                        .iter()
                        .all(|s| (b - 1..=b + 9).contains(s)),
                    "{f} {staff:?}"
                );
            }
        }
        // Every key the editor offers is one the project file keeps by name.
        for (k, _) in KEYS {
            assert!(
                crate::project_io::builtin_name(k) == Some(k),
                "{k} must round-trip through a saved project"
            );
        }
    }

    #[test]
    fn an_accidental_holds_to_the_end_of_the_bar_and_is_taken_back() {
        // C major: C sharp twice (the second needs no mark), then C natural, then in the next
        // bar C sharp again (written again).
        let notes = [
            n(0.0, 1.0, 61),
            n(1.0, 1.0, 61),
            n(2.0, 1.0, 60),
            n(4.0, 1.0, 61),
        ];
        assert_eq!(
            marks(&layout(&notes, &FOUR_BARS, 0)),
            [
                Some(Accidental::Sharp),
                None,
                Some(Accidental::Natural),
                Some(Accidental::Sharp)
            ]
        );
        // In G major the F sharp of the signature needs no mark, an F natural does.
        let notes = [n(0.0, 1.0, 66), n(1.0, 1.0, 65), n(2.0, 1.0, 66)];
        assert_eq!(
            marks(&layout(&notes, &FOUR_BARS, 1)),
            [None, Some(Accidental::Natural), Some(Accidental::Sharp)]
        );
        // In F major a B flat needs none, and a B natural does.
        let notes = [n(0.0, 1.0, 70), n(1.0, 1.0, 71)];
        assert_eq!(
            marks(&layout(&notes, &FOUR_BARS, -1)),
            [None, Some(Accidental::Natural)]
        );
    }

    #[test]
    fn a_note_across_a_bar_line_is_tied_and_odd_lengths_are_split() {
        // A half note starting on the last beat of bar 1: a quarter, tied to a quarter.
        let items = notes_of(&layout(&[n(3.0, 2.0, 64)], &FOUR_BARS, 0));
        assert_eq!(items.len(), 2);
        assert_eq!(
            (items[0].at, items[0].value, items[0].tie_to),
            (3.0, 1.0, Some(4.0))
        );
        assert_eq!(
            (items[1].at, items[1].value, items[1].tie_to),
            (4.0, 1.0, None)
        );
        assert!(items.iter().all(|i| i.note == 0));
        assert!(items[1].accidental.is_none());
        // Five beats from the start of a bar: a whole note tied to a quarter.
        let items = notes_of(&layout(&[n(4.0, 5.0, 64)], &FOUR_BARS, 0));
        assert_eq!(
            items.iter().map(|i| (i.at, i.value)).collect::<Vec<_>>(),
            [(4.0, 4.0), (8.0, 1.0)]
        );
        // A length that is not a note value: 1.25 beats = a quarter and a sixteenth.
        let items = notes_of(&layout(&[n(0.0, 1.25, 64)], &FOUR_BARS, 0));
        assert_eq!(
            items.iter().map(|i| i.value).collect::<Vec<_>>(),
            [1.0, 0.25]
        );
        // A dotted half stays one note.
        let items = notes_of(&layout(&[n(0.0, 3.0, 64)], &FOUR_BARS, 0));
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].value, 3.0);
        // A note that runs past the end of the region is cut there.
        let items = notes_of(&layout(&[n(15.0, 9.0, 64)], &FOUR_BARS, 0));
        assert_eq!(items.iter().map(|i| i.value).sum::<f32>(), 1.0);
        // Start and length are read to sixteenths.
        let items = notes_of(&layout(&[n(0.51, 0.49, 64)], &FOUR_BARS, 0));
        assert_eq!((items[0].at, items[0].value), (0.5, 0.5));
    }

    #[test]
    fn what_a_staff_does_not_play_is_rests() {
        // One treble quarter note at the start of bar 1: the treble staff rests the other
        // three beats (on the beats) and then whole bars; the bass rests in every bar.
        let items = layout(&[n(0.0, 1.0, 72)], &FOUR_BARS, 0);
        assert_eq!(
            rests_of(&items, Staff::Treble),
            [(1.0, 1.0), (2.0, 2.0), (4.0, 4.0), (8.0, 4.0), (12.0, 4.0)]
        );
        assert_eq!(
            rests_of(&items, Staff::Bass),
            [(0.0, 4.0), (4.0, 4.0), (8.0, 4.0), (12.0, 4.0)]
        );
        // A rest starts where it can be counted: the gap from beat 0.5 to 2.
        let items = layout(&[n(0.0, 0.5, 72), n(2.0, 2.0, 72)], &FOUR_BARS, 0);
        assert_eq!(
            rests_of(&items, Staff::Treble)[..2],
            [(0.5, 0.5), (1.0, 1.0)]
        );
        // The notes and rests of a staff add up to its bar.
        for bar in 0..4 {
            let (a, b) = (FOUR_BARS[bar], FOUR_BARS[bar + 1]);
            let mut time = 0.0;
            for it in &items {
                match it {
                    Item::Note(n) if n.staff == Staff::Treble && n.at >= a && n.at < b => {
                        time += n.value
                    }
                    Item::Rest(r) if r.staff == Staff::Treble && r.at >= a && r.at < b => {
                        time += r.value.min(b - r.at)
                    }
                    _ => {}
                }
            }
            assert!((time - 4.0).abs() < 1e-4, "bar {bar}: {time}");
        }
        // Without notes, a whole rest in each bar, on both staves.
        let items = layout(&[], &FOUR_BARS, 0);
        assert_eq!(rests_of(&items, Staff::Treble).len(), 4);
        assert_eq!(rests_of(&items, Staff::Bass).len(), 4);
        // A bar of 3/4 gets one whole rest too.
        let items = layout(&[], &[0.0, 3.0, 6.0], 0);
        assert_eq!(rests_of(&items, Staff::Treble), [(0.0, 4.0), (3.0, 4.0)]);
    }

    #[test]
    fn odd_input_does_not_break_the_layout() {
        let wild = [
            n(f32::NAN, 1.0, 60),
            n(0.0, f32::INFINITY, 60),
            n(-5.0, 1.0, 60),
            n(1.0e9, 1.0, 60),
            n(0.0, 0.0, 255),
        ];
        assert!(!layout(&wild, &FOUR_BARS, 7).is_empty());
        assert!(layout(&wild, &[], 0).is_empty());
        assert!(layout(&[], &[0.0], 0).is_empty());
        // Many notes lay out quickly.
        let many: Vec<Note> = (0..50_000)
            .map(|i| n((i % 4000) as f32 * 0.25, 0.25, 40 + (i % 50) as u8))
            .collect();
        let bars: Vec<f32> = (0..=250).map(|b| b as f32 * 4.0).collect();
        let began = std::time::Instant::now();
        layout(&many, &bars, 2);
        assert!(began.elapsed().as_secs() < 10, "{:?}", began.elapsed());
    }

    #[test]
    fn durations_are_shown_as_the_nearest_note_value() {
        assert_eq!(display_duration(1.0), 1.0);
        assert_eq!(display_duration(0.9), 1.0);
        assert_eq!(display_duration(0.3), 0.25);
        assert_eq!(display_duration(1.4), 1.5);
        assert_eq!(display_duration(2.4), 2.0);
        assert_eq!(display_duration(9.0), 4.0);
        assert_eq!(display_duration(0.01), 0.25);
    }

    #[test]
    fn a_click_finds_the_line_or_space_and_the_staff() {
        let lay = Staves {
            treble_bottom: 100.0,
            bass_bottom: 200.0,
        };
        assert_eq!(lay.step_at(100.0), (Staff::Treble, 37));
        assert_eq!(lay.step_at(100.0 - HALF * 0.9), (Staff::Treble, 38));
        for staff in [Staff::Treble, Staff::Bass] {
            for step in (bottom_step(staff) - 3)..(bottom_step(staff) + 12) {
                assert_eq!(
                    lay.step_at(lay.y(staff, step)),
                    (staff, step),
                    "{staff:?} {step}"
                );
            }
        }
        assert_eq!(lay.y(Staff::Treble, 35), 100.0 + 2.0 * HALF);
        assert_eq!(lay.y(Staff::Bass, 35), 200.0 - 10.0 * HALF);
    }

    #[test]
    fn clicking_the_staff_adds_a_note_in_the_key_and_right_clicking_it_deletes_it() {
        use crate::ui_test::Harness;
        let mut p = Project::demo();
        let mut s = UiState::new();
        let (ti, ri) = (0, 0);
        p.key = "Gmaj"; // F sharp
        let body = Rect::from_min_size(pos2(0.0, 0.0), vec2(1000.0, 420.0));
        let mut h = Harness::new(1000.0, 420.0);
        h.settle(|ui| show(ui, &mut p, &mut s, ti, ri, body));
        // Beat 2 on the top line of the treble staff: F5, an F sharp in G major.
        let lead = 14.0 + 9.0 + 30.0 + BAR_GAP;
        let at = pos2(CLEF_W + lead + 2.0 * 56.0, STRIP_H + 40.0);
        let has = |p: &Project| {
            p.tracks[ti].regions[ri]
                .notes
                .iter()
                .any(|n| n.pitch == 78 && n.start == 2.0 && n.vel == 100 && n.len == 1.0)
        };
        let before = p.tracks[ti].regions[ri].notes.len();
        let rev = p.song_rev;
        assert!(!has(&p));
        h.click(at, |ui| show(ui, &mut p, &mut s, ti, ri, body));
        assert!(has(&p), "an F sharp (the key's), not an F natural");
        assert_eq!(p.tracks[ti].regions[ri].notes.len(), before + 1);
        assert!(p.song_rev > rev, "and the engine is told");
        h.right_click(at, |ui| show(ui, &mut p, &mut s, ti, ri, body));
        assert!(!has(&p), "right-click deleted it");
        assert_eq!(p.tracks[ti].regions[ri].notes.len(), before);
        // A click past the end of the region adds nothing.
        let far = pos2(CLEF_W + lead + 300.0 * 56.0, at.y);
        h.click(far, |ui| show(ui, &mut p, &mut s, ti, ri, body));
        assert_eq!(p.tracks[ti].regions[ri].notes.len(), before);
        // The note sounded for a moment and is let go of.
        for _ in 0..30 {
            h.frame(vec![], |ui| show(ui, &mut p, &mut s, ti, ri, body));
            std::thread::sleep(std::time::Duration::from_millis(12));
        }
        assert!(s
            .audition
            .iter()
            .any(|a| matches!(a, crate::piano_roll::Audition::Off { pitch: 78 })));
    }

    #[test]
    fn the_score_draws_in_every_key_at_any_size_with_extreme_notes() {
        use crate::ui_test::Harness;
        let mut p = Project::demo();
        let mut s = UiState::new();
        let extremes = [0u8, 12, 21, 59, 60, 61, 108, 127];
        for (i, pitch) in extremes.into_iter().enumerate() {
            p.tracks[0].regions[0].notes.push(Note {
                start: i as f32 * 0.25,
                len: [0.01, 0.3, 1.0, 1.4, 2.4, 3.0, 9.0, 0.75][i],
                pitch,
                vel: 100,
                ..Default::default()
            });
        }
        let body = Rect::from_min_size(pos2(0.0, 0.0), vec2(1000.0, 420.0));
        let mut hn = Harness::new(1000.0, 420.0);
        for (key, _) in KEYS {
            p.key = key;
            for _ in 0..2 {
                hn.frame(vec![], |ui| show(ui, &mut p, &mut s, 0, 0, body));
            }
        }
        p.key = "Ebmaj";
        for (w, h) in [(1000.0, 420.0), (400.0, 150.0), (100.0, 60.0)] {
            let body = Rect::from_min_size(pos2(0.0, 0.0), vec2(w, h));
            let mut hn = Harness::new(w, h);
            for _ in 0..3 {
                hn.frame(vec![], |ui| show(ui, &mut p, &mut s, 0, 0, body));
            }
        }
        // A signature change inside the region, and a region of a fraction of a bar.
        p.set_signature_from(3, (3, 4));
        let body = Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 400.0));
        let mut hn = Harness::new(800.0, 400.0);
        hn.frame(vec![], |ui| show(ui, &mut p, &mut s, 0, 0, body));
        p.tracks[0].regions[0].len_bars = 0.3;
        hn.frame(vec![], |ui| show(ui, &mut p, &mut s, 0, 0, body));
    }

    #[test]
    fn the_layout_is_kept_until_the_notes_the_key_or_the_bars_change() {
        let notes = [n(0.0, 1.0, 60), n(1.0, 1.0, 62)];
        let a = fingerprint(&notes, &FOUR_BARS, 0);
        assert_eq!(a, fingerprint(&notes, &FOUR_BARS, 0));
        assert_ne!(a, fingerprint(&notes, &FOUR_BARS, 1));
        assert_ne!(a, fingerprint(&notes, &[0.0, 3.0, 6.0], 0));
        assert_ne!(
            a,
            fingerprint(&[n(0.0, 1.0, 60), n(1.0, 1.0, 63)], &FOUR_BARS, 0)
        );
        assert_ne!(
            a,
            fingerprint(&[n(0.0, 1.0, 60), n(1.5, 1.0, 62)], &FOUR_BARS, 0)
        );
        assert_ne!(a, fingerprint(&notes[..1], &FOUR_BARS, 0));
    }

    #[test]
    fn page_view_wraps_the_bars_into_systems_and_a_click_adds_a_note_there() {
        let mut p = Project::empty();
        p.key = "Cmaj";
        let t = p.add_track(crate::model::TrackKind::Instrument);
        let r = p.add_midi_region(t, 1.0, 40.0).unwrap();
        p.extras.score.page_view = true;
        let mut s = UiState::new();
        let body = Rect::from_min_size(pos2(0.0, 0.0), vec2(600.0, 500.0));
        let mut h = crate::ui_test::Harness::new(600.0, 500.0);
        h.settle(|ui| show(ui, &mut p, &mut s, t, r, body));
        assert!(s.score.pages > 1, "{}", s.score.pages);
        // The second system of the first page takes a note too.
        h.click(pos2(300.0, 300.0), |ui| {
            show(ui, &mut p, &mut s, t, r, body)
        });
        let note = p.tracks[t].regions[r].notes[0];
        assert!(note.start > 4.0, "{}", note.start);
    }

    #[test]
    fn signs_are_drawn_and_a_right_click_removes_one() {
        use crate::model::{Articulation, ScoreSign, SignKind};
        let mut p = Project::empty();
        p.key = "Cmaj";
        let t = p.add_track(crate::model::TrackKind::Instrument);
        let r = p.add_midi_region(t, 1.0, 2.0).unwrap();
        let region = &mut p.tracks[t].regions[r];
        region.notes.push(Note {
            start: 1.0,
            len: 1.0,
            pitch: 72,
            vel: 90,
            ..Default::default()
        });
        region.notes[0].score.finger = 3;
        for kind in [
            SignKind::Dynamic(4),
            SignKind::Crescendo,
            SignKind::Decrescendo,
            SignKind::Slur,
            SignKind::Articulation(Articulation::Accent),
            SignKind::Articulation(Articulation::Fermata),
            SignKind::Text("dolce".into()),
        ] {
            region.extra.signs.push(ScoreSign {
                kind,
                beat: 1.0,
                len: 2.0,
            });
        }
        let mut s = UiState::new();
        let body = Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 400.0));
        let mut h = crate::ui_test::Harness::new(800.0, 400.0);
        h.settle(|ui| show(ui, &mut p, &mut s, t, r, body));
        // The dynamic mark, under the treble staff at beat 2.
        let x = CLEF_W + 14.0 + 30.0 + BAR_GAP + 56.0;
        let treble_bottom = STRIP_H + 40.0 + 4.0 * SPACE;
        h.right_click(pos2(x, treble_bottom + 24.0), |ui| {
            show(ui, &mut p, &mut s, t, r, body)
        });
        assert!(p.tracks[t].regions[r].extra.signs.len() < 7);
    }
}
