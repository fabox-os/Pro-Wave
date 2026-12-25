use super::*;
use crate::smart_targets::Target;
use crate::ViewState;

#[test]
fn the_entry_and_its_key_show_and_hide_the_pane() {
    let mut p = Project::demo();
    let mut s = ViewState::new();
    crate::menus::apply("Show Smart Controls", &mut p, &mut s);
    assert!(crate::menus::checked("Show Smart Controls", &p, &s));
    assert_eq!(
        (FEATURE.shortcut)("Show Smart Controls").unwrap().key,
        Key::B
    );
    crate::menus::apply("Show Smart Controls", &mut p, &mut s);
    assert!(!crate::menus::checked("Show Smart Controls", &p, &s));
}

#[test]
fn a_knob_moves_every_target_over_its_range() {
    let mut p = Project::demo();
    let scope = Scope::Track(0);
    let mut volume = smart_layout::Mapping::new(Target::Volume);
    volume.max = 0.5;
    let mut pan = smart_layout::Mapping::new(Target::Pan);
    pan.invert = true;
    let knob = Knob {
        name: String::new(),
        maps: vec![volume, pan],
    };
    turn(&mut p, scope, &knob, 1.0);
    assert!((p.tracks[0].volume_db + 27.0).abs() < 1e-3);
    assert_eq!(p.tracks[0].pan, -1.0);
    assert!((knob_value(&p, scope, &knob).unwrap() - 1.0).abs() < 1e-3);
    assert_eq!(knob_name(&p, scope, &knob), "Volume");
}
