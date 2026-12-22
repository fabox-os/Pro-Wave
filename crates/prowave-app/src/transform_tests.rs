//! Tests of the MIDI Transform conditions and operations.
use super::*;

fn n(start: f32, len: f32, pitch: u8, vel: u8) -> Note {
    Note {
        start,
        len,
        pitch,
        vel,
        art: 0,
        chan: 0,
    }
}

fn song() -> Vec<Note> {
    vec![
        n(0.0, 0.5, 60, 100),
        n(1.0, 0.5, 64, 80),
        n(1.0, 0.5, 67, 80),
        n(3.0, 0.25, 72, 40),
    ]
}

#[test]
fn conditions_pick_the_notes() {
    let t = Transform {
        pitch: (62, 70),
        ..Transform::default()
    };
    let hits: Vec<bool> = song().iter().map(|x| t.matches(x)).collect();
    assert_eq!(hits, [false, true, true, false]);
    let t = Transform {
        velocity: (50, 90),
        length: (0.4, 1.0),
        ..Transform::default()
    };
    let hits: Vec<bool> = song().iter().map(|x| t.matches(x)).collect();
    assert_eq!(hits, [false, true, true, false]);
    assert!(Transform::default().matches(&n(0.0, 99.0, 0, 1)));
}

#[test]
fn position_and_channel_pick_and_change_notes() {
    let mut notes = song();
    notes[3].chan = 2;
    let t = Transform {
        position: (0.5, 2.0),
        channel_op: ChannelOp::Set(5),
        ..Transform::default()
    };
    assert_eq!(apply(&t, &mut notes, None, 8.0, 1), 2);
    assert_eq!(
        notes.iter().map(|x| x.chan).collect::<Vec<_>>(),
        [0, 5, 5, 2]
    );
    let t = Transform {
        channel: (2, 2),
        ..Transform::default()
    };
    let hits = notes.iter().filter(|x| t.matches(x)).count();
    assert_eq!(hits, 1);
}

#[test]
fn pitch_velocity_and_length_operations() {
    let mut notes = song();
    let changed = apply(&Preset::Transpose.transform(), &mut notes, None, 8.0, 1);
    assert_eq!(changed, 4);
    assert_eq!(
        notes.iter().map(|x| x.pitch).collect::<Vec<_>>(),
        [72, 76, 79, 84]
    );
    // Only the notes that match, and only the ones asked for.
    let mut notes = song();
    let t = Transform {
        pitch: (0, 65),
        pitch_op: PitchOp::Set(10),
        ..Transform::default()
    };
    assert_eq!(apply(&t, &mut notes, Some(&[0, 1, 3, 99]), 8.0, 1), 2);
    assert_eq!(
        notes.iter().map(|x| x.pitch).collect::<Vec<_>>(),
        [10, 10, 67, 72]
    );
    // The top and bottom of the range stop.
    let mut notes = vec![n(0.0, 1.0, 125, 120), n(1.0, 1.0, 2, 3)];
    let t = Transform {
        pitch_op: PitchOp::Add(12),
        velocity_op: VelocityOp::Add(30),
        ..Transform::default()
    };
    apply(&t, &mut notes, None, 8.0, 1);
    assert_eq!(
        (notes[0].pitch, notes[0].vel, notes[1].pitch),
        (127, 127, 14)
    );
    let mut notes = song();
    apply(&Preset::FixedVelocity.transform(), &mut notes, None, 8.0, 1);
    assert!(notes.iter().all(|x| x.vel == 100));
    let mut notes = song();
    let t = Transform {
        velocity_op: VelocityOp::Scale(50),
        length_op: LengthOp::Scale(200),
        ..Transform::default()
    };
    apply(&t, &mut notes, None, 8.0, 1);
    assert_eq!((notes[0].vel, notes[0].len), (50, 1.0));
    let mut notes = song();
    let t = Transform {
        length_op: LengthOp::Set(2.0),
        ..Transform::default()
    };
    apply(&t, &mut notes, None, 8.0, 1);
    assert!(notes.iter().all(|x| x.len == 2.0));
    // Nothing to do: nothing is counted.
    assert_eq!(apply(&Transform::default(), &mut song(), None, 8.0, 1), 0);
}

#[test]
fn legato_holds_each_note_until_the_next_one_starts() {
    let mut notes = song();
    apply(&Preset::Legato.transform(), &mut notes, None, 8.0, 1);
    // The note at 0 reaches the chord at 1; the chord reaches the note at 3; the last
    // note has nothing after it.
    assert_eq!(
        notes.iter().map(|x| x.len).collect::<Vec<_>>(),
        [1.0, 2.0, 2.0, 0.25]
    );
}

#[test]
fn position_operations_keep_notes_inside_the_region() {
    let mut notes = vec![
        n(0.1, 0.5, 60, 90),
        n(1.37, 0.5, 60, 90),
        n(7.9, 0.5, 60, 90),
    ];
    let t = Transform {
        position_op: PositionOp::Quantize {
            grid: 0.25,
            strength: 100,
        },
        ..Transform::default()
    };
    apply(&t, &mut notes, None, 8.0, 1);
    assert_eq!(
        notes.iter().map(|x| x.start).collect::<Vec<_>>(),
        [0.0, 1.25, 8.0]
    );
    let mut notes = vec![n(1.0, 1.0, 60, 90)];
    let half = Transform {
        position_op: PositionOp::Quantize {
            grid: 1.0,
            strength: 50,
        },
        ..Transform::default()
    };
    notes[0].start = 1.4;
    apply(&half, &mut notes, None, 8.0, 1);
    assert!((notes[0].start - 1.2).abs() < 1e-6);
    let mut notes = vec![n(0.2, 1.0, 60, 90), n(7.9, 1.0, 60, 90)];
    let shift = Transform {
        position_op: PositionOp::Shift(-0.5),
        ..Transform::default()
    };
    apply(&shift, &mut notes, None, 8.0, 1);
    assert_eq!(notes[0].start, 0.0, "not before the start");
    let shift = Transform {
        position_op: PositionOp::Shift(5.0),
        ..Transform::default()
    };
    apply(&shift, &mut notes, None, 8.0, 1);
    assert_eq!(notes[1].start, 8.0, "not past the end");
    // Wild numbers do nothing wild.
    for op in [
        PositionOp::Shift(f32::NAN),
        PositionOp::Quantize {
            grid: 0.0,
            strength: 255,
        },
        PositionOp::Quantize {
            grid: f32::NAN,
            strength: 5,
        },
        PositionOp::Randomize(f32::INFINITY),
    ] {
        let mut notes = song();
        apply(
            &Transform {
                position_op: op,
                ..Transform::default()
            },
            &mut notes,
            None,
            8.0,
            1,
        );
        assert!(
            notes.iter().all(|x| x.start.is_finite() && x.start >= 0.0),
            "{op:?}"
        );
    }
}

#[test]
fn humanize_is_random_but_the_same_every_time_and_within_its_limits() {
    let notes: Vec<Note> = (0..50).map(|i| n(i as f32 + 1.0, 0.5, 60, 90)).collect();
    let t = Preset::Humanize.transform();
    let mut a = notes.clone();
    apply(&t, &mut a, None, 100.0, 5);
    let mut b = notes.clone();
    apply(&t, &mut b, None, 100.0, 5);
    assert_eq!(a, b);
    let mut c = notes.clone();
    apply(&t, &mut c, None, 100.0, 6);
    assert_ne!(a, c, "another seed, another take");
    assert!(a.iter().all(|x| (82..=98).contains(&x.vel)));
    assert!(a
        .iter()
        .zip(&notes)
        .all(|(x, y)| (x.start - y.start).abs() <= 0.03 + 1e-6));
    assert!(a.iter().any(|x| x.vel != 90) && a.iter().zip(&notes).any(|(x, y)| x.start != y.start));
}

#[test]
fn the_presets_are_all_there() {
    for p in Preset::ALL {
        let t = p.transform();
        assert_ne!(t, Transform::default(), "{p:?} does something");
        let mut notes = song();
        apply(&t, &mut notes, None, 8.0, 1);
    }
}

#[test]
fn velocities_are_limited_and_ramped() {
    let mut notes = song();
    apply(
        &Preset::VelocityLimiter.transform(),
        &mut notes,
        None,
        8.0,
        1,
    );
    let vels = |notes: &[Note]| notes.iter().map(|x| x.vel).collect::<Vec<_>>();
    assert_eq!(vels(&notes), [100, 80, 80, 40]);
    let t = Transform {
        velocity_op: VelocityOp::Limit(60, 90),
        ..Transform::default()
    };
    apply(&t, &mut notes, None, 8.0, 1);
    assert_eq!(vels(&notes), [90, 80, 80, 60]);
    // From 40 on the first note to 120 on the last, by where each starts.
    apply(&Preset::Crescendo.transform(), &mut notes, None, 8.0, 1);
    assert_eq!(vels(&notes), [40, 67, 67, 120]);
}

#[test]
fn notes_are_turned_over_and_stretched() {
    let mut notes = song();
    apply(&Preset::ReversePitch.transform(), &mut notes, None, 8.0, 1);
    let pitches: Vec<u8> = notes.iter().map(|x| x.pitch).collect();
    assert_eq!(pitches, [72, 68, 65, 60]);
    let mut notes = song();
    apply(
        &Preset::ReversePosition.transform(),
        &mut notes,
        None,
        8.0,
        1,
    );
    // The notes span 0 to 3.25.
    let starts = |notes: &[Note]| notes.iter().map(|x| x.start).collect::<Vec<_>>();
    assert_eq!(starts(&notes), [2.75, 1.75, 1.75, 0.0]);
    let mut notes = song();
    apply(&Preset::HalfSpeed.transform(), &mut notes, None, 4.0, 1);
    assert_eq!(starts(&notes), [0.0, 2.0, 2.0, 6.0], "past the old end");
    assert_eq!(notes[0].len, 1.0);
    apply(&Preset::DoubleSpeed.transform(), &mut notes, None, 8.0, 1);
    assert_eq!(notes, song());
    // Only the chosen notes, measured from the first of them.
    apply(
        &Preset::HalfSpeed.transform(),
        &mut notes,
        Some(&[1, 3]),
        8.0,
        1,
    );
    assert_eq!(starts(&notes), [0.0, 1.0, 1.0, 5.0]);
}

#[test]
fn note_lengths_are_fixed_or_bounded() {
    let lengths = |preset: Preset| {
        let mut notes = vec![
            n(0.0, 0.1, 60, 90),
            n(1.0, 0.4, 60, 90),
            n(2.0, 2.0, 60, 90),
        ];
        apply(&preset.transform(), &mut notes, None, 8.0, 1);
        notes.iter().map(|x| x.len).collect::<Vec<_>>()
    };
    assert_eq!(lengths(Preset::FixedLength), [0.25, 0.25, 0.25]);
    assert_eq!(lengths(Preset::MaximumLength), [0.1, 0.4, 0.5]);
    assert_eq!(lengths(Preset::MinimumLength), [0.25, 0.4, 2.0]);
}
