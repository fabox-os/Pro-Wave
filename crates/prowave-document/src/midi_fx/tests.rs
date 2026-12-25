use super::*;

fn note(start: f64, end: f64, pitch: u8) -> NoteEvent {
    NoteEvent {
        start_beat: start,
        end_beat: end,
        pitch,
        vel: 100,
        track: 3,
    }
}

fn slot(fx: MidiFx) -> FxSlot {
    FxSlot { fx, on: true }
}

fn pitches(notes: &[NoteEvent]) -> Vec<u8> {
    notes.iter().map(|n| n.pitch).collect()
}

#[test]
fn transposer_and_velocity_move_notes_and_drop_what_leaves_the_range() {
    let notes = vec![note(0.0, 1.0, 60), note(1.0, 2.0, 120)];
    let up = apply(&[slot(MidiFx::Transposer { semitones: 12 })], notes.clone());
    assert_eq!(pitches(&up), [72], "127 is the top");
    let down = apply(
        &[slot(MidiFx::Transposer { semitones: -12 })],
        notes.clone(),
    );
    assert_eq!(pitches(&down), [48, 108]);
    let v = apply(
        &[slot(MidiFx::Velocity { add: 20, scale: 50 })],
        notes.clone(),
    );
    assert_eq!(v[0].vel, 70);
    let hard = apply(
        &[slot(MidiFx::Velocity {
            add: 100,
            scale: 200,
        })],
        notes,
    );
    assert_eq!(hard[0].vel, 127);
}

#[test]
fn a_switched_off_effect_does_nothing_and_a_chain_runs_in_order() {
    let notes = vec![note(0.0, 1.0, 60)];
    let off = FxSlot {
        fx: MidiFx::Transposer { semitones: 5 },
        on: false,
    };
    assert_eq!(apply(&[off], notes.clone()), notes);
    // Chord then transpose: the whole chord moves. Transpose then scale: a note off the
    // scale is pulled in afterwards.
    let chain = [
        slot(MidiFx::Chord {
            kind: ChordKind::Major,
        }),
        slot(MidiFx::Transposer { semitones: 2 }),
    ];
    assert_eq!(pitches(&apply(&chain, notes.clone())), [62, 66, 69]);
    let chain = [
        slot(MidiFx::Transposer { semitones: 1 }),
        slot(MidiFx::Scale {
            root: 0,
            minor: false,
        }),
    ];
    assert_eq!(
        pitches(&apply(&chain, notes)),
        [60],
        "61 is not in C major: down to 60"
    );
}

#[test]
fn the_scale_quantizer_picks_the_nearest_note_of_the_scale() {
    // C major: black keys go down (the nearer white key is a tie, so the lower one).
    let major: Vec<u8> = (60..72).map(|p| in_scale(p, 0, false)).collect();
    assert_eq!(major, [60, 60, 62, 62, 64, 65, 65, 67, 67, 69, 69, 71]);
    // A minor from root 9 has the same notes as C major; C minor has Eb.
    assert_eq!(in_scale(63, 0, true), 63);
    assert_eq!(in_scale(64, 0, true), 63);
    assert_eq!(in_scale(61, 9, true), 60, "A minor, 61 -> 60");
    assert!((0..128).all(|p| in_scale(p, 5, false) <= 127));
}

#[test]
fn a_chord_trigger_adds_the_chord_on_every_note() {
    let notes = vec![note(0.0, 1.0, 60), note(2.0, 3.0, 125)];
    for kind in ChordKind::ALL {
        let out = apply(&[slot(MidiFx::Chord { kind })], notes.clone());
        assert!(out.len() >= 2 + kind.intervals().len() - 1, "{kind:?}");
        assert!(out.iter().all(|n| n.pitch <= 127 && n.track == 3));
    }
    let m = apply(
        &[slot(MidiFx::Chord {
            kind: ChordKind::MinorSeventh,
        })],
        notes,
    );
    assert_eq!(pitches(&m[..4]), [60, 63, 67, 70]);
    assert!(
        m[4..].iter().all(|n| n.start_beat == 2.0) && m.len() == 4 + 1,
        "the top of 125 is cut"
    );
}

#[test]
fn the_repeater_repeats_a_held_note_at_its_rate() {
    let out = apply(
        &[slot(MidiFx::Repeater {
            rate: StepRate::Eighth,
        })],
        vec![note(1.0, 3.0, 60), note(4.0, 4.2, 62)],
    );
    let starts: Vec<f64> = out.iter().map(|n| n.start_beat).collect();
    assert_eq!(starts, [1.0, 1.5, 2.0, 2.5, 4.0]);
    assert!(out.iter().all(|n| n.end_beat - n.start_beat <= 0.45 + 1e-9));
    assert!(out
        .iter()
        .all(|n| n.end_beat <= 4.2 + 1e-9 || n.start_beat < 4.0));
}

#[test]
fn the_arpeggiator_plays_a_held_chord_one_note_at_a_time() {
    let chord = vec![note(0.0, 4.0, 67), note(0.0, 4.0, 60), note(0.0, 4.0, 64)];
    let arp = |pattern, octaves| {
        apply(
            &[slot(MidiFx::Arpeggiator {
                rate: StepRate::Quarter,
                pattern,
                octaves,
                gate: 50,
            })],
            chord.clone(),
        )
    };
    assert_eq!(pitches(&arp(ArpPattern::Up, 1)), [60, 64, 67, 60]);
    let eighths = apply(
        &[slot(MidiFx::Arpeggiator {
            rate: StepRate::Eighth,
            pattern: ArpPattern::Up,
            octaves: 1,
            gate: 100,
        })],
        chord.clone(),
    );
    assert_eq!(pitches(&eighths), [60, 64, 67, 60, 64, 67, 60, 64]);
    assert_eq!(eighths[1].start_beat, 0.5);
    assert!((eighths[0].end_beat - 0.5).abs() < 1e-9);
    let two = apply(
        &[slot(MidiFx::Arpeggiator {
            rate: StepRate::Eighth,
            pattern: ArpPattern::Down,
            octaves: 2,
            gate: 100,
        })],
        chord.clone(),
    );
    assert_eq!(pitches(&two[..6]), [79, 76, 72, 67, 64, 60]);
    let updown = apply(
        &[slot(MidiFx::Arpeggiator {
            rate: StepRate::Eighth,
            pattern: ArpPattern::UpDown,
            octaves: 1,
            gate: 100,
        })],
        chord.clone(),
    );
    assert_eq!(pitches(&updown[..6]), [60, 64, 67, 64, 60, 64]);
    // Random is a shuffle of the same notes, the same every time.
    let r1 = pitches(&arp(ArpPattern::Random, 1));
    assert_eq!(r1, pitches(&arp(ArpPattern::Random, 1)));
    // Two chords one after the other each get their own run, a single note is repeated.
    let two_chords = apply(
        &[slot(MidiFx::Arpeggiator {
            rate: StepRate::Quarter,
            pattern: ArpPattern::Up,
            octaves: 1,
            gate: 100,
        })],
        vec![note(0.0, 2.0, 60), note(0.0, 2.0, 64), note(2.0, 4.0, 62)],
    );
    assert_eq!(pitches(&two_chords), [60, 64, 62, 62]);
    assert!(apply(
        &[slot(MidiFx::Arpeggiator {
            rate: StepRate::Quarter,
            pattern: ArpPattern::Up,
            octaves: 1,
            gate: 50
        })],
        vec![]
    )
    .is_empty());
}

#[test]
fn the_randomizer_is_random_but_the_same_every_time_and_within_its_limits() {
    let notes: Vec<NoteEvent> = (0..40)
        .map(|i| note(i as f64, i as f64 + 0.5, 60))
        .collect();
    let fx = MidiFx::Randomizer {
        pitch: 3,
        velocity: 20,
        timing: 50,
        seed: 5,
    };
    let a = apply(&[slot(fx.clone())], notes.clone());
    assert_eq!(a, apply(&[slot(fx)], notes.clone()));
    assert_eq!(a.len(), 40);
    assert!(a.iter().all(|n| (57..=63).contains(&n.pitch)));
    assert!(a.iter().all(|n| (80..=120).contains(&n.vel)));
    assert!(a.iter().any(|n| n.pitch != 60) && a.iter().any(|n| n.vel != 100));
    assert!(a
        .iter()
        .all(|n| n.end_beat > n.start_beat && n.start_beat >= 0.0));
    let moved = a
        .iter()
        .zip(&notes)
        .map(|(x, y)| (x.start_beat - y.start_beat).abs())
        .fold(0.0, f64::max);
    assert!(moved > 0.01 && moved <= 0.125 + 1e-9, "{moved}");
    // With nothing to randomise, nothing changes.
    let none = MidiFx::Randomizer {
        pitch: 0,
        velocity: 0,
        timing: 0,
        seed: 1,
    };
    assert_eq!(apply(&[slot(none)], notes.clone()), notes);
}

#[test]
fn the_lfo_shapes_swing_between_minus_one_and_one() {
    for shape in LfoShape::ALL {
        let values: Vec<f64> = (0..64).map(|i| shape.at(i as f64 / 64.0, 0, 3)).collect();
        assert!(values.iter().all(|v| (-1.0..=1.0).contains(v)), "{shape:?}");
        assert_eq!(LfoShape::from_index(shape.index()), shape);
    }
    assert!((LfoShape::Sine.at(0.25, 0, 0) - 1.0).abs() < 1e-12);
    assert!(LfoShape::Sine.at(0.0, 0, 0).abs() < 1e-12);
    assert_eq!(LfoShape::Triangle.at(0.0, 0, 0), -1.0);
    assert_eq!(LfoShape::Triangle.at(0.5, 0, 0), 1.0);
    assert_eq!(LfoShape::Saw.at(0.0, 0, 0), -1.0);
    assert_eq!(LfoShape::Square.at(0.1, 0, 0), 1.0);
    assert_eq!(LfoShape::Square.at(0.6, 0, 0), -1.0);
    // Random holds a value for a cycle and differs from cycle to cycle.
    let a = LfoShape::Random.at(0.2, 5, 1);
    assert_eq!(a, LfoShape::Random.at(0.9, 5, 1));
    assert_ne!(a, LfoShape::Random.at(0.2, 6, 1));
    // Phases before the start work too.
    assert!(LfoShape::Sine.at(-0.25, -1, 0) < 0.0);
}

#[test]
fn a_modulator_moves_velocity_or_pitch_with_the_cycle() {
    // A sine of 2 beats: 0 at beat 0, the top at 0.5, 0 at 1, the bottom at 1.5.
    let notes = vec![
        note(0.0, 0.2, 60),
        note(0.5, 0.7, 60),
        note(1.0, 1.2, 60),
        note(1.5, 1.7, 60),
    ];
    let fx = |target| {
        slot(MidiFx::Modulator {
            shape: LfoShape::Sine,
            period: 3,
            depth: 100,
            target,
            seed: 1,
        })
    };
    let v = apply(&[fx(ModTarget::Velocity)], notes.clone());
    assert_eq!(
        v.iter().map(|n| n.vel).collect::<Vec<_>>(),
        [100, 127, 100, 37]
    );
    let p = apply(&[fx(ModTarget::Pitch)], notes.clone());
    assert_eq!(pitches(&p), [60, 72, 60, 48]);
    // Half the depth, half the swing.
    let half = apply(
        &[slot(MidiFx::Modulator {
            shape: LfoShape::Sine,
            period: 3,
            depth: 50,
            target: ModTarget::Pitch,
            seed: 1,
        })],
        notes.clone(),
    );
    assert_eq!(pitches(&half), [60, 66, 60, 54]);
    // A controller does not touch the notes.
    let c = apply(&[fx(ModTarget::Controller { number: 74 })], notes.clone());
    assert_eq!(c, notes);
}

#[test]
fn a_controller_modulator_sends_the_cycle_as_controller_changes() {
    let chain = [slot(MidiFx::Modulator {
        shape: LfoShape::Triangle,
        period: 4, // 4 beats
        depth: 100,
        target: ModTarget::Controller { number: 74 },
        seed: 1,
    })];
    let c = controls(&chain, 0.0, 8.0);
    assert!(c.iter().all(|x| x.number == 74 && x.value <= 127));
    assert!(c.windows(2).all(|w| w[0].beat <= w[1].beat));
    // A triangle starts at the bottom, reaches the top at the middle of the cycle.
    assert_eq!(
        c[0],
        ModControl {
            beat: 0.0,
            number: 74,
            value: 1
        }
    );
    let top = c.iter().find(|x| x.beat == 2.0).unwrap();
    assert_eq!(top.value, 127);
    let max_gap = c
        .windows(2)
        .map(|w| w[1].beat - w[0].beat)
        .fold(0.0, f64::max);
    assert!(
        max_gap <= 0.25 + 1e-9,
        "a change at least every quarter beat: {max_gap}"
    );
    // A value that does not move is not sent again.
    let flat = [slot(MidiFx::Modulator {
        shape: LfoShape::Sine,
        period: 3,
        depth: 0,
        target: ModTarget::Controller { number: 7 },
        seed: 1,
    })];
    assert_eq!(
        controls(&flat, 0.0, 100.0),
        [ModControl {
            beat: 0.0,
            number: 7,
            value: 64
        }]
    );
    // Modulators of other targets, switched off ones and empty spans send nothing.
    let off = FxSlot {
        fx: chain[0].fx.clone(),
        on: false,
    };
    assert!(controls(&[off], 0.0, 8.0).is_empty());
    assert!(controls(&chain, 5.0, 5.0).is_empty());
    assert!(controls(&chain, f64::NAN, 5.0).is_empty());
    let velocity = [slot(MidiFx::Modulator {
        shape: LfoShape::Sine,
        period: 3,
        depth: 50,
        target: ModTarget::Velocity,
        seed: 1,
    })];
    assert!(controls(&velocity, 0.0, 8.0).is_empty());
}

#[test]
fn settings_round_trip_through_numbers_and_wild_ones_are_repaired() {
    for fx in MidiFx::all_defaults() {
        let script = match &fx {
            MidiFx::Scripter { source } => source.clone(),
            _ => String::new(),
        };
        assert_eq!(
            MidiFx::from_parts(fx.name(), &fx.numbers(), &script),
            Some(fx)
        );
    }
    let fx = MidiFx::Arpeggiator {
        rate: StepRate::EighthTriplet,
        pattern: ArpPattern::UpDown,
        octaves: 3,
        gate: 40,
    };
    assert_eq!(MidiFx::from_numbers("arpeggiator", &fx.numbers()), Some(fx));
    assert_eq!(MidiFx::from_numbers("polka", &[]), None);
    let m = MidiFx::Modulator {
        shape: LfoShape::Random,
        period: 5,
        depth: 70,
        target: ModTarget::Controller { number: 74 },
        seed: 9,
    };
    assert_eq!(MidiFx::from_numbers("modulator", &m.numbers()), Some(m));
    let wild_mod =
        MidiFx::from_numbers("modulator", &[99.0, 99.0, 999.0, 2.0, 999.0, -5.0]).unwrap();
    assert_eq!(
        wild_mod,
        MidiFx::Modulator {
            shape: LfoShape::Sine,
            period: 7,
            depth: 100,
            target: ModTarget::Controller { number: 127 },
            seed: 0
        }
    );
    let wild = MidiFx::from_numbers("arpeggiator", &[99.0, 99.0, 99.0, 999.0]).unwrap();
    assert_eq!(
        wild,
        MidiFx::Arpeggiator {
            rate: StepRate::Sixteenth,
            pattern: ArpPattern::Up,
            octaves: 4,
            gate: 100
        }
    );
    let nan = MidiFx::from_numbers("transposer", &[f32::NAN]).unwrap();
    assert_eq!(nan, MidiFx::Transposer { semitones: 0 });
    assert_eq!(
        MidiFx::from_numbers("velocity", &[]),
        Some(MidiFx::Velocity { add: 0, scale: 100 })
    );
}

#[test]
fn effects_stop_at_the_limit_instead_of_using_all_the_memory() {
    let notes: Vec<NoteEvent> = (0..5_000)
        .map(|i| note(i as f64, i as f64 + 1.0e6, 60))
        .collect();
    let chain = [
        slot(MidiFx::Repeater {
            rate: StepRate::ThirtySecond,
        }),
        slot(MidiFx::Chord {
            kind: ChordKind::Seventh,
        }),
    ];
    let began = std::time::Instant::now();
    let out = apply(&chain, notes);
    assert!(out.len() <= MAX_FX_NOTES);
    assert!(began.elapsed().as_secs() < 20, "{:?}", began.elapsed());
    // Many chords one after another through the arpeggiator.
    let chords: Vec<NoteEvent> = (0..20_000)
        .flat_map(|i| {
            (0..4).map(move |k| note(i as f64 * 200.0, i as f64 * 200.0 + 199.0, 40 + k * 4))
        })
        .collect();
    let out = apply(
        &[slot(MidiFx::Arpeggiator {
            rate: StepRate::ThirtySecond,
            pattern: ArpPattern::Random,
            octaves: 4,
            gate: 100,
        })],
        chords,
    );
    assert!(out.len() <= MAX_FX_NOTES);
}
