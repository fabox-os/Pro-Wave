//! View > Show Session Player: the editor of the selected Session Player region (Pro Wave has
//! the Drummer), docked where the Piano Roll is.
use crate::editor_pane::{self, Pane};
use crate::i18n::tr;
use crate::menu_features::Feature;
use crate::model::{Generator, Project, Region};
use crate::UiState;
use egui::Ui;

const LABELS: &[&str] = &["Show Session Player"];

pub(crate) const FEATURE: Feature = Feature {
    labels: LABELS,
    checkable: LABELS,
    checked: |_, _, s| editor_pane::docked(s, Pane::Session),
    apply: |_, _, s| editor_pane::toggle(s, Pane::Session),
    ..Feature::NONE
};

pub(crate) fn is_drummer(r: &Region) -> bool {
    matches!(
        r.generated.as_ref().map(|g| &g.source),
        Some(Generator::Drummer(_))
    )
}

pub(crate) fn draw(ui: &mut Ui, p: &mut Project, s: &mut UiState) {
    crate::step_pane::generated_editor(
        ui,
        p,
        s,
        is_drummer,
        tr("Select a Session Player region to shape how it plays."),
        "New Drummer Region",
    );
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::model::TrackKind;

    #[test]
    fn the_entry_docks_the_session_player_and_draws_a_drummer_region() {
        let mut p = Project::demo();
        let mut s = UiState::new();
        crate::menus::apply("Show Session Player", &mut p, &mut s);
        assert!(crate::menus::checked("Show Session Player", &p, &s));
        let t = p.add_track(TrackKind::Instrument);
        let r = p.add_generated_region(t, true, 1.0).unwrap();
        s.tracks.select_only(t, r);
        assert!(is_drummer(&p.tracks[t].regions[r]));
        let mut h = crate::ui_test::Harness::new(900.0, 320.0);
        h.settle(|ui| editor_pane::dock(ui, &mut p, &mut s, Pane::Session));
        crate::menus::apply("Show Session Player", &mut p, &mut s);
        assert!(!crate::menus::checked("Show Session Player", &p, &s));
    }
}
