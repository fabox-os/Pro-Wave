//! What the project file keeps of how it is looked at (screensets, hidden tracks on show, the
//! score's page): saved with the project, but not an edit for Undo to step back over.
use crate::file_commands::content;
use crate::model::Project;
use prowave_project::{ProjectDoc, ProjectExtrasDoc};

/// [`content`] without the view state.
pub fn edited(p: &Project) -> ProjectDoc {
    let mut doc = content(p);
    if let Some(extras) = &mut doc.extras {
        extras.screensets.clear();
        extras.screenset = 0;
        extras.hide_view = false;
        extras.score = Default::default();
        if *extras == ProjectExtrasDoc::default() {
            doc.extras = None;
        }
    }
    doc
}

/// Keeps the view as it is when `state` takes the place of `now`.
pub fn keep_view(state: &mut Project, now: &Project) {
    state.extras.screensets = now.extras.screensets.clone();
    state.extras.hide_view = now.extras.hide_view;
    state.extras.score = now.extras.score.clone();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Layout;
    use crate::undo::History;

    #[test]
    fn view_state_is_saved_but_is_not_an_undo_step() {
        let mut p = Project::demo();
        let mut h = History::new(&p);
        let layout = Layout { open: 3, bottom: 1 };
        p.extras.screensets.slots.insert(12, layout);
        p.extras.hide_view = true;
        assert!(!h.record(&p), "looking is not editing");
        assert!(content(&p) != content(&Project::demo()), "but it is saved");
        p.tempo = 90.0;
        assert!(h.record(&p));
        assert!(h.undo(&mut p));
        assert_eq!(p.extras.screensets.slots.get(&12), Some(&layout));
        assert!(p.extras.hide_view);
    }
}
