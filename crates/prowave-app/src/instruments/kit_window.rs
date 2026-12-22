//! Drum Kit Designer: the synthesized acoustic kit seen from above. A press on a piece plays
//! and picks it; below are its model, level, pan, tuning and damping, and the levels of the
//! four microphones.

use egui::{pos2, vec2, Align2, Color32, FontId, Pos2, Sense, Shape, Stroke, Ui};
use prowave_engine::drumkit::{model_names, KitPreset, KitSettings, Piece, PIECES};

use super::common::{hold_key, slider};
use crate::i18n::tr;
use crate::model::Project;
use crate::UiState;

const VIEW: egui::Vec2 = vec2(520.0, 250.0);

/// The piece the window shows.
pub struct View {
    pub piece: Piece,
}

impl Default for View {
    fn default() -> Self {
        Self { piece: Piece::Kick }
    }
}

/// Where a piece stands in the picture, how large, and whether it is a cymbal.
fn place(piece: Piece) -> (Pos2, f32, bool) {
    match piece {
        Piece::Kick => (pos2(262.0, 176.0), 58.0, false),
        Piece::Snare => (pos2(168.0, 186.0), 34.0, false),
        Piece::HiHat => (pos2(78.0, 160.0), 36.0, true),
        Piece::HighTom => (pos2(212.0, 88.0), 32.0, false),
        Piece::MidTom => (pos2(304.0, 88.0), 35.0, false),
        Piece::FloorTom => (pos2(380.0, 184.0), 44.0, false),
        Piece::Crash => (pos2(112.0, 56.0), 46.0, true),
        Piece::Ride => (pos2(424.0, 78.0), 54.0, true),
    }
}

/// The piece under `p`, a position within the picture; the smallest when they overlap.
pub fn piece_at(p: Pos2) -> Option<Piece> {
    Piece::ALL
        .into_iter()
        .filter(|&piece| {
            let (at, r, _) = place(piece);
            at.distance(p) <= r
        })
        .min_by(|&a, &b| place(a).1.total_cmp(&place(b).1))
}

fn picture(ui: &mut Ui, s: &mut UiState, ti: usize, kit: &KitSettings) {
    let (rect, response) = ui.allocate_exact_size(VIEW, Sense::click_and_drag());
    let g = ui.painter_at(rect);
    g.rect_filled(rect, 8.0, Color32::from_rgb(0x24, 0x21, 0x20));
    // Far pieces first.
    let mut order = Piece::ALL;
    order.sort_by(|&a, &b| place(a).0.y.total_cmp(&place(b).0.y));
    for piece in order {
        let (at, r, cymbal) = place(piece);
        let center = rect.min + at.to_vec2();
        let picked = s.instruments.kit_view.piece == piece;
        let down = s.instruments.held == Some(piece.key());
        let muted = kit.pieces[piece.index()].mute;
        let edge = if picked {
            Color32::from_rgb(0xff, 0x9f, 0x40)
        } else {
            Color32::from_gray(0x90)
        };
        if cymbal {
            let brass = if muted {
                Color32::from_gray(0x55)
            } else if down {
                Color32::from_rgb(0xf2, 0xd2, 0x7a)
            } else {
                Color32::from_rgb(0xb8, 0x95, 0x45)
            };
            g.add(Shape::circle_filled(center, r, brass));
            for ring in [0.75, 0.5, 0.18] {
                g.circle_stroke(
                    center,
                    r * ring,
                    Stroke::new(1.0, Color32::from_black_alpha(70)),
                );
            }
        } else {
            let head = if muted {
                Color32::from_gray(0x55)
            } else if down {
                Color32::from_rgb(0x8c, 0xb8, 0xf0)
            } else {
                Color32::from_rgb(0xd8, 0xd4, 0xcc)
            };
            g.circle_filled(center, r, Color32::from_rgb(0x7a, 0x2f, 0x2a));
            g.circle_filled(center, r - 6.0, head);
            // The tension rods.
            for k in 0..8 {
                let a = k as f32 * std::f32::consts::TAU / 8.0;
                let out = vec2(a.cos(), a.sin());
                g.circle_filled(center + out * (r - 3.0), 2.0, Color32::from_gray(0xc0));
            }
        }
        g.circle_stroke(center, r, Stroke::new(if picked { 2.5 } else { 1.0 }, edge));
        g.text(
            center,
            Align2::CENTER_CENTER,
            tr(piece.name()),
            FontId::proportional(11.0),
            Color32::from_gray(0x18),
        );
    }
    if response.is_pointer_button_down_on() && ui.input(|i| i.pointer.primary_pressed()) {
        if let Some(pos) = response.interact_pointer_pos() {
            if let Some(piece) = piece_at((pos - rect.min).to_pos2()) {
                s.instruments.kit_view.piece = piece;
                hold_key(s, ti, piece.key(), 100);
            }
        }
    }
}

/// The settings of the picked piece.
fn piece_settings(ui: &mut Ui, kit: &mut KitSettings, piece: Piece) {
    let p = &mut kit.pieces[piece.index().min(PIECES - 1)];
    ui.strong(tr(piece.name()));
    egui::Grid::new("kit_piece").num_columns(2).show(ui, |ui| {
        ui.label(tr("Model"));
        let names = model_names(piece);
        let chosen = usize::from(p.model).min(names.len() - 1);
        egui::ComboBox::from_id_salt("kit_piece_model")
            .selected_text(tr(names[chosen]))
            .show_ui(ui, |ui| {
                for (i, name) in names.iter().enumerate() {
                    ui.selectable_value(&mut p.model, i as u8, tr(name));
                }
            });
        ui.end_row();
        slider(ui, tr("Level"), &mut p.level_db, -60.0..=6.0, " dB", false);
        slider(ui, tr("Pan"), &mut p.pan, -1.0..=1.0, "", false);
        slider(ui, tr("Tune"), &mut p.tune, -6.0..=6.0, " st", false);
        slider(ui, tr("Damping"), &mut p.damping, 0.0..=1.0, "", false);
        ui.label(tr("Mute"));
        ui.checkbox(&mut p.mute, "");
        ui.end_row();
    });
}

/// The four microphones and the room.
fn mics(ui: &mut Ui, kit: &mut KitSettings) {
    let m = &mut kit.mics;
    ui.strong(tr("Microphones"));
    ui.horizontal(|ui| {
        for (label, db) in [
            (tr("Close"), &mut m.close_db),
            (tr("Overheads"), &mut m.overhead_db),
            (tr("Room"), &mut m.room_db),
            (tr("Bleed"), &mut m.bleed_db),
        ] {
            ui.vertical(|ui| {
                ui.add(
                    egui::Slider::new(db, -60.0..=6.0)
                        .vertical()
                        .show_value(false),
                );
                ui.label(label);
                ui.small(format!("{db:.0} dB"));
            });
        }
    });
    egui::Grid::new("kit_room").num_columns(2).show(ui, |ui| {
        slider(ui, tr("Room Size"), &mut m.room_size, 0.0..=1.0, "", false);
        slider(
            ui,
            tr("Overhead Height"),
            &mut m.overhead_height,
            0.0..=1.0,
            "",
            false,
        );
    });
}

pub fn show(ctx: &egui::Context, p: &mut Project, s: &mut UiState) {
    let Some(ti) = s.instruments.kit else { return };
    let Some(current) = p.tracks.get(ti).and_then(|t| t.acoustic) else {
        s.instruments.kit = None;
        return;
    };
    let mut kit = current;
    let mut open = true;
    let title = format!("{} · {}", tr("Drum Kit Designer"), p.tracks[ti].name);
    egui::Window::new(title)
        .id(egui::Id::unique("drum_kit_designer_window"))
        .open(&mut open)
        .resizable(false)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                for preset in KitPreset::ALL {
                    let on = preset.settings() == kit;
                    if ui.selectable_label(on, tr(preset.name())).clicked() {
                        kit = preset.settings();
                    }
                }
            });
            picture(ui, s, ti, &kit);
            ui.separator();
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| piece_settings(ui, &mut kit, s.instruments.kit_view.piece));
                ui.add_space(12.0);
                ui.vertical(|ui| mics(ui, &mut kit));
            });
        });
    if kit != current {
        p.tracks[ti].acoustic = Some(kit.clamped());
    }
    if !open {
        super::common::stop_key(s);
        s.instruments.kit = None;
    }
}
