use super::*;
use crate::editor_pane::Pane;
use crate::model::TrackKind;
use crate::Bottom;
use crate::ViewState;

#[test]
fn performers_are_listed_and_open_their_editor() {
    let mut p = Project::demo();
    let mut s = ViewState::new();
    p.tracks.clear();
    let d = p.add_track(TrackKind::Drummer);
    assert_eq!(performers(&p)[0].count, 0, "a Drummer track with no region");
    p.add_generated_region(d, true, 1.0).unwrap();
    p.add_generated_region(d, true, 9.0).unwrap();
    let sing = p.add_track(TrackKind::Instrument);
    p.add_generated_region(sing, false, 1.0).unwrap();
    p.tracks[sing].regions[0].generated = None;
    p.tracks[sing].regions[0].aria = Some(Default::default());
    assert_eq!(performers(&p).len(), 1, "words alone make no singer");
    p.tracks[sing].kind = TrackKind::Aria;
    let list = performers(&p);
    assert_eq!(list.len(), 2);
    assert_eq!((list[0].role, list[0].count), (Role::Drummer, 2));
    assert_eq!((list[1].role, list[1].track), (Role::Singer, sing));
    open(&mut p, &mut s, list[0]);
    assert!(s.bottom == Bottom::Pane(Pane::Session));
    assert_eq!(s.tracks.selected, Some((d, 0)));
    open(&mut p, &mut s, list[1]);
    assert!(s.aria.open);
}
