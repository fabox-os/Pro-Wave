
use super::*;
use crate::groove_quantize::template_of_notes;

fn note(start: f32, vel: u8) -> Note {
    Note {
        start,
        len: 0.25,
        pitch: 60,
        vel,
        ..Default::default()
    }
}

#[test]
fn q_range_limits_a_grid_quantize() {
    // 0.02 of a beat is 19 ticks, 0.1 is 96.
    let mut notes = [note(1.02, 90), note(2.1, 90)];
    let near = Settings {
        range: 30,
        ..Settings::default()
    };
    near.apply(&mut notes, &[0, 1], &[]);
    assert_eq!((notes[0].start, notes[1].start), (1.0, 2.1));
    let mut notes = [note(1.02, 90), note(2.1, 90)];
    let far = Settings {
        range: -30,
        ..Settings::default()
    };
    far.apply(&mut notes, &[0, 1], &[]);
    assert_eq!((notes[0].start, notes[1].start), (1.02, 2.0));
}

#[test]
fn a_chosen_groove_replaces_the_grid() {
    let grooves = [Saved {
        name: "late".into(),
        template: template_of_notes(&[note(0.08, 30)], 4.0).unwrap(),
    }];
    let mut notes = [note(4.0, 90)];
    let settings = Settings {
        groove: Some(0),
        velocity: 100,
        ..Settings::default()
    };
    settings.apply(&mut notes, &[0], &grooves);
    assert!((notes[0].start - 4.08).abs() < 1e-5 && notes[0].vel == 30);
    // A groove that is gone leaves the grid.
    settings.apply(&mut notes, &[0], &[]);
    assert_eq!(notes[0].start, 4.0);
}
