
use super::view::Staves;
use super::HALF;
use super::*;
use crate::model::Note;

use crate::score_engrave::bottom_step;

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
