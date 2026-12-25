use super::*;
use crate::model::Insert;
use crate::ViewState;
use prowave_engine::FxKind;

#[test]
fn learn_maps_the_next_control_moved_to_the_knob() {
    let mut p = Project::demo();
    let mut s = ViewState::new();
    p.selected_track = 0;
    p.tracks[0].inserts = vec![Insert::new(FxKind::Reverb)];
    s.smart.knob = 2;
    let scope = Scope::Track(0);
    s.smart.learn = Some(begin(&p, scope, 2));
    poll(&mut p, &mut s);
    assert!(s.smart.learn.is_some(), "nothing moved yet");
    // The user turns a control in the effect's window.
    let info = FxKind::Reverb.params()[1];
    p.tracks[0].inserts[0].params[1] = if p.tracks[0].inserts[0].params[1] > info.min {
        info.min
    } else {
        info.max
    };
    poll(&mut p, &mut s);
    assert!(s.smart.learn.is_none());
    let want = Target::Fx {
        slot: 0,
        kind: FxKind::Reverb,
        param: 1,
    };
    let layout = smart_layout::custom(&p, scope).unwrap();
    assert!(layout.knobs[2].maps.iter().any(|m| m.target == want));
    assert!(s.status.is_some());
    assert!(!add(&mut p, scope, 2, want), "already there");
    assert!(!add(&mut p, scope, 99, want));
}

#[test]
fn choosing_another_knob_stops_learning() {
    let mut p = Project::demo();
    let mut s = ViewState::new();
    let scope = crate::smart_controls::scope(&p, &s);
    s.smart.learn = Some(begin(&p, scope, 0));
    s.smart.knob = 1;
    poll(&mut p, &mut s);
    assert!(s.smart.learn.is_none());
}
