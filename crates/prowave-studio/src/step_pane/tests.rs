use crate::model::Project;
use crate::ViewState;

#[test]
fn the_entries_dock_and_open_the_step_sequencer() {
    let mut p = Project::demo();
    let mut s = ViewState::new();
    crate::menus::apply("Show Step Sequencer", &mut p, &mut s);
    assert!(crate::menus::checked("Show Step Sequencer", &p, &s));
    crate::menus::apply("Step Sequencer", &mut p, &mut s);
    assert!(s.editors.steps);
}
