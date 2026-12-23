//! The interface of [`prowave_studio::session_player`].

#[cfg(test)]
use crate::editor_pane;
#[cfg(test)]
use crate::editor_pane::Pane;
use crate::i18n::tr;
use crate::model::{Generator, Project, Region};
use crate::UiState;
use egui::Ui;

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
