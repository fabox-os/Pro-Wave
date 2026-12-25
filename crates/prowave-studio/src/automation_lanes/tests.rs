use super::*;
use crate::ViewState;

#[test]
fn the_two_kinds_of_lane_exclude_each_other_and_hide_all_closes_everything() {
    let mut p = Project::demo();
    let mut s = ViewState::new();
    assert!(!enabled("Hide All Automation", &p, &s));
    apply("Show Track Automation", &mut p, &mut s);
    assert!(checked("Show Track Automation", &p, &s));
    apply("Show Region Automation", &mut p, &mut s);
    assert!(!checked("Show Track Automation", &p, &s));
    assert!(checked("Show Region Automation", &p, &s));
    s.mixer.auto_editor.track = Some(0);
    apply("Hide All Automation", &mut p, &mut s);
    assert_eq!(s.auto_lanes.shown, None);
    assert_eq!(s.mixer.auto_editor.track, None);
}
