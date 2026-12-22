//! View > Show Step Sequencer (docked) and Window > Step Sequencer (its own window): the grid
//! of the selected Pattern region, drawn by [`crate::step_editor`].
use crate::editor_pane::{self, Pane};
use crate::i18n::tr;
use crate::menu_features::Feature;
use crate::model::{Generator, Project, Region};
use crate::UiState;
use egui::Ui;

const LABELS: &[&str] = &["Show Step Sequencer", "Step Sequencer"];

pub(crate) const FEATURE: Feature = Feature {
    labels: LABELS,
    checkable: &["Show Step Sequencer"],
    checked: |_, _, s| editor_pane::docked(s, Pane::Steps),
    apply: |label, _, s| {
        if label == "Step Sequencer" {
            editor_pane::open_window(s, Pane::Steps);
        } else {
            editor_pane::toggle(s, Pane::Steps);
        }
    },
    show: |ctx, p, s| editor_pane::window(ctx, p, s, Pane::Steps),
    ..Feature::NONE
};

fn is_pattern(r: &Region) -> bool {
    matches!(
        r.generated.as_ref().map(|g| &g.source),
        Some(Generator::Pattern(_))
    )
}

pub(crate) fn draw(ui: &mut Ui, p: &mut Project, s: &mut UiState) {
    generated_editor(
        ui,
        p,
        s,
        is_pattern,
        tr("Select a Pattern region to edit its steps."),
        "New Pattern Region",
    );
}

/// The editor of the region `fits` picks, or `message` with a button that runs `entry` (a Track
/// menu entry that makes such a region).
pub(crate) fn generated_editor(
    ui: &mut Ui,
    p: &mut Project,
    s: &mut UiState,
    fits: fn(&Region) -> bool,
    message: &str,
    entry: &str,
) {
    if let Some((t, r)) = editor_pane::region_for(p, s, fits) {
        let body = ui.max_rect();
        crate::step_editor::show(ui, p, s, t, r, body);
        return;
    }
    let can = crate::menus::enabled(entry, p, s);
    if editor_pane::empty(ui, message, Some((tr(entry), can))) {
        crate::menus::apply(entry, p, s);
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::model::TrackKind;

    #[test]
    fn the_entries_dock_and_open_the_step_sequencer() {
        let mut p = Project::demo();
        let mut s = UiState::new();
        crate::menus::apply("Show Step Sequencer", &mut p, &mut s);
        assert!(crate::menus::checked("Show Step Sequencer", &p, &s));
        crate::menus::apply("Step Sequencer", &mut p, &mut s);
        assert!(s.editors.steps);
    }

    /// With no Pattern region the pane offers to make one, and then edits it.
    #[test]
    fn the_empty_pane_makes_a_pattern_region() {
        let mut p = Project::demo();
        let mut s = UiState::new();
        let t = p.add_track(TrackKind::Instrument);
        p.selected_track = t;
        let mut h = crate::ui_test::Harness::new(900.0, 320.0);
        // The button is the only widget under the message, a third of the way down.
        for y in (100..220).step_by(6) {
            h.click(egui::pos2(450.0, y as f32), |ui| draw(ui, &mut p, &mut s));
            if !p.tracks[t].regions.is_empty() {
                break;
            }
        }
        assert_eq!(p.tracks[t].regions.len(), 1);
        assert!(is_pattern(&p.tracks[t].regions[0]));
        assert_eq!(s.tracks.selected, Some((t, 0)));
        h.settle(|ui| draw(ui, &mut p, &mut s));
    }
}
