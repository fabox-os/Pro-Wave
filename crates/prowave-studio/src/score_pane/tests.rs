use super::*;
use crate::Bottom;
use crate::ViewState;

#[test]
fn the_entries_dock_and_open_the_score() {
    let mut p = Project::demo();
    let mut s = ViewState::new();
    crate::menus::apply("Show Score Editor", &mut p, &mut s);
    assert!(s.bottom == Bottom::Pane(Pane::Score));
    assert!(crate::menus::checked("Show Score Editor", &p, &s));
    crate::menus::apply("Show Score Editor", &mut p, &mut s);
    assert!(!crate::menus::checked("Show Score Editor", &p, &s));
    assert!(!s.editors.score);
    crate::menus::apply("Score Editor", &mut p, &mut s);
    assert!(s.editors.score);
}
