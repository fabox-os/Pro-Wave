use super::*;
use crate::model::{Control, Note, Project};

#[test]
fn a_region_gets_a_lane_for_each_pitch_and_controller() {
    let mut r = Project::demo().tracks[0].regions[0].clone();
    r.notes = vec![
        Note {
            pitch: 36,
            vel: 100,
            ..Note::default()
        },
        Note {
            pitch: 42,
            vel: 80,
            start: 0.5,
            ..Note::default()
        },
    ];
    r.controls = vec![Control {
        start: 0.0,
        num: 11,
        val: 9,
        chan: 0,
    }];
    assert_eq!(
        lanes_of(&r),
        [Lane::Note(42), Lane::Note(36), Lane::Control(11)]
    );
    let kick = Lane::Note(36);
    assert_eq!(value(&r, kick, 0), Some(100));
    assert!(set(&mut r, kick, 4, Some(90)));
    assert_eq!(value(&r, kick, 4), Some(90));
    assert!(!set(&mut r, kick, 4, Some(90)), "nothing to change");
    assert!(set(&mut r, kick, 4, Some(0)) && value(&r, kick, 4) == Some(1));
    assert!(set(&mut r, kick, 4, None) && value(&r, kick, 4).is_none());
    let wheel = Lane::Control(11);
    assert!(set(&mut r, wheel, 2, Some(500)));
    assert_eq!(value(&r, wheel, 2), Some(127));
    assert_eq!(value(&r, wheel, 0), Some(9));
    assert!(set(&mut r, wheel, 0, None));
    assert_eq!(r.controls.len(), 1);
}
