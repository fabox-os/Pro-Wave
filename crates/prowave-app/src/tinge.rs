//! Tinge, region colours (View > Show Colors, and Color Regions by Track Color).
//!
//! The Colors window holds the 32 colours of Assign Track Color. A click on a colour gives it to
//! the selected regions, or, with no region selected, to the selected track. A region with its
//! own colour keeps it when its track's colour changes; Color Regions by Track Color takes it
//! away again. The window stays open while you work, and each click changes the project in one
//! go, so each is one undo step. The colour is saved with the region in the project file.
use crate::egui_edge::ToColor32;
use crate::i18n::tr;
use crate::model::Project;
use crate::rgb::Rgb;
use crate::track_dialogs::TRACK_COLORS;
use crate::UiState;
use egui::{vec2, Color32, Sense, Stroke, StrokeKind};

/// Swatches in a row of the window.
const PER_ROW: usize = 8;

/// The regions the window colours: the selected regions that are there.
fn targets(p: &Project, s: &UiState) -> Vec<(usize, usize)> {
    s.tracks
        .selection()
        .into_iter()
        .filter(|&(t, r)| p.tracks.get(t).is_some_and(|tr| r < tr.regions.len()))
        .collect()
}

/// The colour the window marks as current: that of the first selected region (its own, or its
/// track's), or the selected track's.
pub(crate) fn current(p: &Project, s: &UiState) -> Option<Rgb> {
    match targets(p, s).first() {
        Some(&(t, r)) => {
            let track = &p.tracks[t];
            Some(track.regions[r].params.color.unwrap_or(track.color))
        }
        None => p.tracks.get(p.selected_track).map(|t| t.color),
    }
}

/// A colour picked in the window: the selected regions take it, or, with none selected, the
/// selected track. Returns whether anything changed.
pub(crate) fn give_color(p: &mut Project, s: &UiState, color: Rgb) -> bool {
    let regions = targets(p, s);
    if regions.is_empty() {
        let Some(t) = p.tracks.get_mut(p.selected_track) else {
            return false;
        };
        let changed = t.color != color;
        t.color = color;
        return changed;
    }
    let mut changed = false;
    for (t, r) in regions {
        let params = &mut p.tracks[t].regions[r].params;
        changed |= params.color != Some(color);
        params.color = Some(color);
    }
    changed
}

/// Whether Color Regions by Track Color has something to do: a selected region with its own
/// colour.
pub(crate) fn can_reset(p: &Project, s: &UiState) -> bool {
    targets(p, s)
        .into_iter()
        .any(|(t, r)| p.tracks[t].regions[r].params.color.is_some())
}

/// Color Regions by Track Color: the selected regions take their track's colour again.
pub(crate) fn color_by_track(p: &mut Project, s: &UiState) {
    for (t, r) in targets(p, s) {
        p.tracks[t].regions[r].params.color = None;
    }
}

/// Draws the Colors window while it is open, and gives a clicked colour to the selection.
pub fn show(ctx: &egui::Context, p: &mut Project, s: &mut UiState) {
    if !s.show_colors {
        return;
    }
    let now = current(p, s);
    let mut picked = None;
    let mut open = true;
    egui::Window::new(tr("Colours"))
        .id(egui::Id::unique("tinge_window"))
        .open(&mut open)
        .resizable(false)
        .show(ctx, |ui| {
            egui::Grid::new("tinge-swatches")
                .spacing([6.0, 6.0])
                .show(ui, |ui| {
                    for (k, color) in TRACK_COLORS.into_iter().enumerate() {
                        let (rect, resp) = ui.allocate_exact_size(vec2(34.0, 22.0), Sense::click());
                        let g = ui.painter();
                        g.rect_filled(rect, 3.0, color.color32());
                        g.rect_stroke(
                            rect,
                            3.0,
                            Stroke::new(1.0, Color32::from_black_alpha(140)),
                            StrokeKind::Inside,
                        );
                        if resp.hovered() {
                            g.rect_filled(rect, 3.0, Color32::from_white_alpha(28));
                        }
                        if now == Some(color) {
                            g.rect_stroke(
                                rect.expand(2.0),
                                4.0,
                                Stroke::new(2.0, Color32::WHITE),
                                StrokeKind::Outside,
                            );
                        }
                        if resp.clicked() {
                            picked = Some(color);
                        }
                        if (k + 1) % PER_ROW == 0 {
                            ui.end_row();
                        }
                    }
                });
        });
    if let Some(color) = picked {
        give_color(p, s, color);
    }
    if !open {
        s.show_colors = false;
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::model::TrackKind;
    use crate::waker::Waker;

    /// Two instrument tracks with two regions on the first and one on the second.
    fn rig() -> (Project, UiState) {
        let mut p = Project::empty();
        p.tracks.clear();
        p.add_track(TrackKind::Instrument);
        p.add_track(TrackKind::Instrument);
        p.add_empty_region(0, 1.0).unwrap();
        p.add_empty_region(0, 3.0).unwrap();
        p.add_empty_region(1, 1.0).unwrap();
        (p, UiState::new())
    }

    #[test]
    fn a_colour_goes_to_the_selected_regions_or_else_to_the_selected_track() {
        let (mut p, mut s) = rig();
        let red = TRACK_COLORS[4];
        s.tracks.select_many(&[(0, 0), (1, 0)]);
        assert!(give_color(&mut p, &s, red));
        assert_eq!(p.tracks[0].regions[0].params.color, Some(red));
        assert_eq!(p.tracks[1].regions[0].params.color, Some(red));
        assert_eq!(p.tracks[0].regions[1].params.color, None, "not selected");
        assert_ne!(p.tracks[0].color, red, "the tracks keep their colour");
        assert!(!give_color(&mut p, &s, red), "nothing changed");
        // No region selected: the selected track takes it.
        s.tracks.clear_selection();
        p.selected_track = 1;
        let blue = TRACK_COLORS[1];
        assert!(give_color(&mut p, &s, blue));
        assert_eq!(p.tracks[1].color, blue);
        assert_eq!(current(&p, &s), Some(blue));
    }

    #[test]
    fn a_region_keeps_its_own_colour_when_its_track_changes_and_by_track_takes_it_away() {
        let (mut p, mut s) = rig();
        let green = TRACK_COLORS[0];
        s.tracks.select_only(0, 0);
        give_color(&mut p, &s, green);
        assert_eq!(current(&p, &s), Some(green));
        p.tracks[0].color = TRACK_COLORS[5];
        assert_eq!(current(&p, &s), Some(green), "its own colour");
        assert!(can_reset(&p, &s));
        color_by_track(&mut p, &s);
        assert_eq!(p.tracks[0].regions[0].params.color, None);
        assert_eq!(current(&p, &s), Some(TRACK_COLORS[5]), "the track's again");
        assert!(!can_reset(&p, &s));
    }

    #[test]
    fn the_region_colour_is_saved_in_the_project_file_and_odd_files_still_open() {
        let (mut p, _) = rig();
        let purple = TRACK_COLORS[3];
        p.tracks[0].regions[1].params.color = Some(purple);
        let (doc, _) = crate::project_io::to_doc(&p);
        assert_eq!(doc.tracks[0].regions[1].color, Some(purple.to_array()));
        assert_eq!(doc.tracks[0].regions[0].color, None);
        let dir = tempfile::tempdir().unwrap();
        let (q, _) = crate::project_io::from_doc(&doc, dir.path(), &Waker::default());
        assert_eq!(q.tracks[0].regions[1].params.color, Some(purple));
        assert_eq!(q.tracks[0].regions[0].params.color, None);
    }
}
