//! The windows of the effects crate's effects: the usual header (power, name, Bypass, Reset)
//! over the controls, gathered in named groups; the Delay Designer, the Pedalboard, Match EQ
//! and ChromaVerb add their own displays.

use crate::fx_tap::Tap;
use crate::fx_ui::Edit;
use crate::fxp_common::{sections, Ctl};
use crate::model::{Insert, Track};
use egui::{Color32, CornerRadius, RichText, Stroke, Ui};
use prowave_engine::FxKind;

/// What the window needs to know about the strip it belongs to.
pub(crate) struct Face<'a> {
    pub(crate) track: &'a Track,
    pub(crate) ti: usize,
    pub(crate) slot: usize,
    pub(crate) beat: f64,
    pub(crate) title: &'a str,
    pub(crate) family: &'a str,
    pub(crate) accent: Color32,
}

pub(crate) struct Outcome {
    pub(crate) edited: Insert,
    pub(crate) edits: Vec<Edit>,
    pub(crate) open: bool,
}

/// The groups of `kind`, each in a titled frame.
fn controls(ui: &mut Ui, ctl: &mut Ctl, kind: FxKind) {
    for (title, params) in sections(kind) {
        ui.label(RichText::new(title).size(10.5).color(ctl.accent));
        egui::Frame::NONE
            .fill(Color32::from_black_alpha(60))
            .stroke(Stroke::new(1.0, Color32::from_white_alpha(14)))
            .corner_radius(CornerRadius::same(5))
            .inner_margin(egui::Margin::symmetric(6, 4))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    for &param in params {
                        ctl.control(ui, param);
                    }
                });
            });
        ui.add_space(4.0);
    }
}

/// The effect's window.
pub(crate) fn window(ctx: &egui::Context, insert: &Insert, face: &Face, tap: &mut Tap) -> Outcome {
    let mut open = true;
    let mut ctl = Ctl::new(insert, face.track, face.slot, face.beat, face.accent);
    let width = match insert.kind {
        FxKind::DelayDesigner | FxKind::Pedalboard => 760.0,
        _ => 660.0,
    };
    let frame = egui::Frame::NONE
        .fill(Color32::from_rgb(0x1a, 0x1b, 0x1e))
        .stroke(Stroke::new(1.0, Color32::from_rgb(0x30, 0x33, 0x3a)))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(egui::Margin::ZERO);
    egui::Window::new(face.title)
        .id(egui::Id::unique("fx_window"))
        .open(&mut open)
        .resizable(false)
        .default_pos(egui::pos2(60.0, 60.0))
        .frame(frame)
        .show(ctx, |ui| {
            ui.set_width(width + 24.0);
            let mut edits = Vec::new();
            crate::fx_ui::header(ui, &mut ctl.insert, &mut edits, face.family, face.accent);
            egui::Frame::NONE
                .inner_margin(egui::Margin::symmetric(12, 10))
                .show(ui, |ui| {
                    ui.set_width(width);
                    let room = (ctx.content_rect().height() - 180.0).max(240.0);
                    egui::ScrollArea::vertical()
                        .max_height(room)
                        // Else the window keeps its first height and cuts the controls off.
                        .min_scrolled_height(room)
                        .show(ui, |ui| match ctl.insert.kind {
                            FxKind::DelayDesigner => crate::fxp_delay_designer::body(ui, &mut ctl),
                            FxKind::Pedalboard => crate::fxp_pedalboard::body(ui, &mut ctl),
                            FxKind::MatchEq => {
                                tap.listen(face.ti, face.slot);
                                crate::fxp_match_eq::body(ui, &mut ctl, tap);
                            }
                            FxKind::ChromaVerb => {
                                crate::fxp_chromaverb::display(ui, &ctl);
                                controls(ui, &mut ctl, FxKind::ChromaVerb);
                            }
                            kind => controls(ui, &mut ctl, kind),
                        });
                });
        });
    Outcome {
        edited: ctl.insert,
        edits: ctl.edits,
        open,
    }
}
