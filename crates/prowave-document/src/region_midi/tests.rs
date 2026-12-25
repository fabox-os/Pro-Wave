use super::*;
use crate::model::Note;

fn note(start: f32, len: f32, pitch: u8, vel: u8) -> Note {
    Note {
        start,
        len,
        pitch,
        vel,
        ..Default::default()
    }
}

fn starts(notes: &[Note]) -> Vec<f32> {
    notes.iter().map(|n| n.start).collect()
}

#[test]
fn swing_strength_and_range_move_notes_to_the_grid() {
    let notes = [note(0.1, 0.25, 60, 100), note(0.55, 0.25, 60, 100)];
    let mut m = MidiParams::default();
    assert_eq!(starts(&m.play(&notes, Some(0.5), &[])), [0.0, 0.5]);
    assert_eq!(starts(&m.play(&notes, None, &[])), [0.1, 0.55]);
    // Off-beats at two thirds of the pair.
    m.q_swing = 66;
    assert_eq!(starts(&m.play(&notes, Some(0.5), &[])), [0.0, 0.66]);
    m.q_swing = 50;
    m.q_strength = 50;
    let half = starts(&m.play(&notes, Some(0.5), &[]));
    assert!((half[0] - 0.05).abs() < 1e-6 && (half[1] - 0.525).abs() < 1e-6);
    m.q_strength = 100;
    // 0.1 of a quarter is 96 ticks, 0.05 is 48.
    m.q_range = 60;
    assert_eq!(starts(&m.play(&notes, Some(0.5), &[])), [0.1, 0.5]);
    m.q_range = -60;
    assert_eq!(starts(&m.play(&notes, Some(0.5), &[])), [0.0, 0.55]);
}

#[test]
fn flam_rolls_a_chord_from_the_bottom_or_the_top() {
    let chord = [note(1.0, 1.0, 64, 90), note(1.0, 1.0, 60, 90)];
    let mut m = MidiParams {
        q_flam: 96,
        ..MidiParams::default()
    };
    assert_eq!(starts(&m.play(&chord, None, &[])), [1.1, 1.0]);
    m.q_flam = -96;
    assert_eq!(starts(&m.play(&chord, None, &[])), [1.0, 1.1]);
}

#[test]
fn gate_time_and_dynamics_shape_length_and_velocity() {
    let notes = [note(0.0, 0.5, 60, 104), note(2.0, 0.5, 62, 24)];
    let played = |gate, dynamics| {
        let m = MidiParams {
            gate,
            dynamics,
            ..MidiParams::default()
        };
        let out = m.play(&notes, None, &[]);
        (
            out.iter().map(|n| n.len).collect::<Vec<_>>(),
            out.iter().map(|n| n.vel).collect::<Vec<_>>(),
        )
    };
    let same = Dynamics::Percent(100);
    assert_eq!(played(Gate::Percent(200), same).0, [1.0, 1.0]);
    assert_eq!(played(Gate::Legato, same).0, [2.0, 0.5]);
    assert_eq!(played(Gate::Fixed, same).0, [FIXED_LEN, FIXED_LEN]);
    let gate = Gate::Percent(100);
    assert_eq!(played(gate, Dynamics::Percent(50)).1, [84, 44]);
    assert_eq!(played(gate, Dynamics::Percent(200)).1, [127, 1]);
    assert_eq!(played(gate, Dynamics::Fixed).1, [64, 64]);
}

#[test]
fn the_project_file_keeps_them_and_clamps_nonsense() {
    assert_eq!(MidiParams::default().to_doc(), None);
    let m = MidiParams {
        q_swing: 62,
        q_strength: 80,
        q_range: -12,
        q_flam: 30,
        dynamics: Dynamics::Fixed,
        gate: Gate::Legato,
        clip_length: true,
        score: false,
        groove: Some(2),
        q_velocity: -40,
        q_length: 100,
    };
    assert_eq!(MidiParams::from_doc(m.to_doc().as_ref()), m);
    let odd = prowave_project::RegionMidiDoc {
        q_swing: 200,
        q_strength: 250,
        q_range: i16::MIN,
        q_flam: i16::MAX,
        dynamics: 9000,
        gate: 9000,
        clip_length: false,
        score: true,
        groove: None,
        q_velocity: i8::MIN,
        q_length: i8::MAX,
    };
    let m = MidiParams::from_doc(Some(&odd));
    assert_eq!((m.q_velocity, m.q_length), (-100, 100));
    assert_eq!(
        (m.q_swing, m.q_strength, m.q_range, m.q_flam),
        (75, 100, -960, 960)
    );
    assert_eq!(
        (m.dynamics, m.gate),
        (Dynamics::Percent(400), Gate::Percent(400))
    );
}
