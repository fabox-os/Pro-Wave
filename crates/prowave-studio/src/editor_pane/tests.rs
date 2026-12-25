use super::*;
use crate::model::TrackKind;
use crate::ViewState;

#[test]
fn toggling_docks_and_hides_a_pane() {
    let mut s = ViewState::new();
    toggle(&mut s, Pane::Score);
    assert!(docked(&s, Pane::Score));
    toggle(&mut s, Pane::Steps);
    assert!(docked(&s, Pane::Steps) && !docked(&s, Pane::Score));
    toggle(&mut s, Pane::Steps);
    assert!(s.bottom == Bottom::Mixer);
}

#[test]
fn the_editors_show_the_selected_region_or_the_first_of_the_track() {
    let mut p = Project::demo();
    let mut s = ViewState::new();
    let t = p.add_track(TrackKind::Instrument);
    let r = p.add_generated_region(t, false, 1.0).unwrap();
    p.selected_track = t;
    let pattern = |r: &Region| r.generated.is_some();
    assert_eq!(region_for(&p, &s, pattern), Some((t, r)));
    // A selected region that does not fit is not replaced by another one.
    s.tracks.select_only(0, 0);
    assert_eq!(region_for(&p, &s, pattern), None);
    s.tracks.select_only(t, r);
    assert_eq!(region_for(&p, &s, pattern), Some((t, r)));
}
