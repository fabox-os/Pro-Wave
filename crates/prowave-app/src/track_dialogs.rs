//! The interface of [`prowave_studio::track_dialogs`].
pub(crate) use prowave_studio::track_dialogs::*;

use crate::egui_edge::ToColor32;
use crate::i18n::tr;
use crate::model::{HeaderPart, Project};
use crate::track_icons::{draw_icon, IconKind};
use egui::{vec2, Color32, Sense, Stroke};

/// Draws the open window, if any, and applies what the user chose.
pub fn show(ctx: &egui::Context, p: &mut Project, s: &mut crate::UiState) {
    let Some(mut dialog) = s.track_dialog.take() else {
        return;
    };
    // A dialog about a track that is gone (deleted while the window was open) just closes.
    if dialog.track().is_some_and(|t| t >= p.tracks.len()) {
        return;
    }
    let mut open = true;
    let mut done = false;
    let title = match &dialog {
        TrackDialog::Rename { .. } => tr("Rename Track"),
        TrackDialog::Color { .. } => tr("Assign Track Color…"),
        TrackDialog::Icon { .. } => tr("Assign Track Icon…"),
        TrackDialog::Header => tr("Configure Track Header…"),
    };
    egui::Window::new(title)
        .id(egui::Id::unique("track_dialog"))
        .open(&mut open)
        .resizable(false)
        .show(ctx, |ui| {
            ui.set_min_width(300.0);
            match &mut dialog {
                TrackDialog::Rename { track, name } => {
                    let track = *track;
                    ui.add(egui::TextEdit::singleline(name).char_limit(MAX_TRACK_NAME));
                    let ok = !name.trim().is_empty();
                    ui.horizontal(|ui| {
                        if ui.add_enabled(ok, egui::Button::new(tr("OK"))).clicked()
                            && rename_track(p, track, name.as_str())
                        {
                            done = true;
                        }
                        if ui.button(tr("Cancel")).clicked() {
                            done = true;
                        }
                    });
                }
                TrackDialog::Color { track } => {
                    let track = *track;
                    let current = p.tracks[track].color;
                    ui.horizontal_wrapped(|ui| {
                        for color in TRACK_COLORS {
                            let (r, resp) =
                                ui.allocate_exact_size(vec2(26.0, 26.0), Sense::click());
                            let g = ui.painter_at(r);
                            g.rect_filled(r.shrink(2.0), 3.0, color.color32());
                            if color == current {
                                g.rect_stroke(
                                    r.shrink(1.0),
                                    3.0,
                                    Stroke::new(2.0, Color32::WHITE),
                                    egui::StrokeKind::Inside,
                                );
                            }
                            if resp.clicked() {
                                p.tracks[track].color = color;
                                done = true;
                            }
                        }
                    });
                }
                TrackDialog::Icon { track } => {
                    let track = *track;
                    let chosen = p.tracks[track].icon;
                    if ui
                        .selectable_label(chosen.is_none(), tr("Automatic"))
                        .clicked()
                    {
                        p.tracks[track].icon = None;
                        done = true;
                    }
                    ui.horizontal_wrapped(|ui| {
                        for kind in IconKind::ALL {
                            let (r, resp) =
                                ui.allocate_exact_size(vec2(40.0, 40.0), Sense::click());
                            let g = ui.painter_at(r);
                            if chosen == Some(kind) {
                                g.rect_filled(r, 4.0, Color32::from_gray(0x44));
                            }
                            draw_icon(&g, r.shrink(4.0), kind);
                            if resp.clicked() {
                                p.tracks[track].icon = Some(kind);
                                done = true;
                            }
                        }
                    });
                }
                TrackDialog::Header => {
                    for part in HeaderPart::ALL {
                        let mut shown = !p.header_hidden.contains(&part);
                        if ui.checkbox(&mut shown, part_label(part)).changed() {
                            set_header_part(p, part, shown);
                        }
                    }
                }
            }
        });
    if open && !done {
        s.track_dialog = Some(dialog);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui_test::Harness;

    #[test]
    fn every_colour_and_icon_has_a_distinct_choice() {
        for (i, a) in TRACK_COLORS.iter().enumerate() {
            assert!(
                TRACK_COLORS[i + 1..].iter().all(|b| b != a),
                "{a:?} repeats"
            );
        }
        for (i, a) in IconKind::ALL.iter().enumerate() {
            assert!(IconKind::ALL[i + 1..].iter().all(|b| b != a));
            assert_eq!(IconKind::from_name(a.name()), Some(*a));
        }
        assert_eq!(IconKind::from_name("nope"), None);
    }

    #[test]
    fn every_header_part_has_a_name_that_round_trips() {
        for part in HeaderPart::ALL {
            assert_eq!(HeaderPart::from_name(part.name()), Some(part));
        }
        assert_eq!(HeaderPart::from_name("nope"), None);
    }

    #[test]
    fn rename_trims_limits_and_refuses_an_empty_name() {
        let mut p = Project::demo();
        assert!(rename_track(&mut p, 0, "  Lead Vox  "));
        assert_eq!(p.tracks[0].name, "Lead Vox");
        assert!(!rename_track(&mut p, 0, "   "), "blank");
        assert_eq!(p.tracks[0].name, "Lead Vox");
        assert!(!rename_track(&mut p, 999, "x"), "no such track");
        let long = "é".repeat(MAX_TRACK_NAME + 10);
        assert!(rename_track(&mut p, 1, &long));
        assert_eq!(p.tracks[1].name.chars().count(), MAX_TRACK_NAME);
    }

    #[test]
    fn hiding_and_showing_a_header_part_is_undone_by_showing_it_again() {
        let mut p = Project::demo();
        set_header_part(&mut p, HeaderPart::Pan, false);
        set_header_part(&mut p, HeaderPart::Pan, false);
        assert_eq!(p.header_hidden, vec![HeaderPart::Pan], "no duplicates");
        set_header_part(&mut p, HeaderPart::Pan, true);
        assert!(p.header_hidden.is_empty());
    }

    #[test]
    fn the_menu_opens_the_right_window_for_the_selected_track() {
        let mut p = Project::demo();
        p.selected_track = 1;
        let name = p.tracks[1].name.clone();
        assert_eq!(
            open_for("Rename Track", &p),
            Some(TrackDialog::Rename { track: 1, name })
        );
        assert_eq!(
            open_for("Assign Track Color…", &p),
            Some(TrackDialog::Color { track: 1 })
        );
        assert_eq!(
            open_for("Assign Track Icon…", &p),
            Some(TrackDialog::Icon { track: 1 })
        );
        assert_eq!(
            open_for("Configure Track Header…", &p),
            Some(TrackDialog::Header)
        );
        assert_eq!(open_for("Cut", &p), None);
        // No track selected (past the end): the track dialogs do not open.
        p.selected_track = 999;
        assert_eq!(open_for("Assign Track Color…", &p), None);
        assert_eq!(open_for("Rename Track", &p), None);
    }

    /// Runs the window for a few frames; returns what it left open.
    fn run(p: &mut Project, s: &mut crate::UiState) {
        let mut h = Harness::new(900.0, 700.0);
        for _ in 0..3 {
            h.frame(vec![], |ui| show(ui.ctx(), p, s));
        }
    }

    #[test]
    fn every_dialog_draws_and_stays_open_until_chosen() {
        for dialog in [
            TrackDialog::Rename {
                track: 0,
                name: "Vox".into(),
            },
            TrackDialog::Color { track: 0 },
            TrackDialog::Icon { track: 0 },
            TrackDialog::Header,
        ] {
            let (mut p, mut s) = (Project::demo(), crate::UiState::new());
            s.track_dialog = Some(dialog.clone());
            run(&mut p, &mut s);
            assert_eq!(s.track_dialog, Some(dialog));
        }
    }

    #[test]
    fn a_dialog_about_a_removed_track_closes() {
        let (mut p, mut s) = (Project::demo(), crate::UiState::new());
        s.track_dialog = Some(TrackDialog::Color { track: 999 });
        run(&mut p, &mut s);
        assert!(s.track_dialog.is_none());
    }
}
