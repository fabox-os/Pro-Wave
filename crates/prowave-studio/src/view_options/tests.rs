use super::*;
use crate::ViewState;

#[test]
fn each_entry_switches_its_own_option() {
    let (mut p, mut s) = (Project::empty(), ViewState::new());
    for label in LABELS {
        assert!((FEATURE.checked)(label, &p, &s), "{label} starts on");
        (FEATURE.apply)(label, &mut p, &mut s);
        assert!(!(FEATURE.checked)(label, &p, &s), "{label}");
    }
    let o = &s.view;
    assert!(!(o.track_header || o.ruler || o.grid || o.markers || o.advanced_tools));
}
