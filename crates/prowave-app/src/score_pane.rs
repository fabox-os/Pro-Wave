//! The interface of [`prowave_studio::score_pane`].
pub(crate) use prowave_studio::score_pane::*;

use crate::editor_pane::{self, Pane};
use crate::i18n::tr;
use crate::model::Project;
use crate::UiState;
use egui::Ui;

/// The entries' window and per-frame work.
pub(crate) fn frame(ctx: &egui::Context, p: &mut Project, s: &mut UiState) {
    editor_pane::window(ctx, p, s, Pane::Score);
    // A note just added stops sounding even when the score went away meanwhile.
    crate::score::pointer_of::release_heard(s, ctx.input(|i| i.time));
}

/// The score of the selected MIDI region, or why there is none to show.
pub(crate) fn draw(ui: &mut Ui, p: &mut Project, s: &mut UiState) {
    let (t, r) = match region(p, s) {
        Ok(at) => at,
        Err(why) => {
            editor_pane::empty(ui, tr(why), None);
            return;
        }
    };
    let body = ui.max_rect();
    crate::score::show(ui, p, s, t, r, body);
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::Bottom;

    #[test]
    fn the_entries_dock_and_open_the_score() {
        let mut p = Project::demo();
        let mut s = UiState::new();
        crate::menus::apply("Show Score Editor", &mut p, &mut s);
        assert!(s.bottom == Bottom::Pane(Pane::Score));
        assert!(crate::menus::checked("Show Score Editor", &p, &s));
        crate::menus::apply("Show Score Editor", &mut p, &mut s);
        assert!(!crate::menus::checked("Show Score Editor", &p, &s));
        assert!(!s.editors.score);
        crate::menus::apply("Score Editor", &mut p, &mut s);
        assert!(s.editors.score);
    }

    /// The docked score edits the region: a click on a staff adds a note.
    #[test]
    fn a_click_in_the_docked_score_adds_a_note() {
        let mut p = Project::demo();
        let mut s = UiState::new();
        let t = p.add_track(crate::model::TrackKind::Instrument);
        let r = p.add_generated_region(t, false, 1.0).unwrap();
        p.tracks[t].regions[r].generated = None;
        p.tracks[t].regions[r].notes.clear();
        s.tracks.select_only(t, r);
        let mut h = crate::ui_test::Harness::new(900.0, 320.0);
        h.settle(|ui| editor_pane::dock(ui, &mut p, &mut s, Pane::Score));
        // Somewhere on the treble staff, right of the clef and signatures.
        h.click(egui::pos2(300.0, 100.0), |ui| {
            editor_pane::dock(ui, &mut p, &mut s, Pane::Score)
        });
        assert_eq!(p.tracks[t].regions[r].notes.len(), 1);
    }
}
