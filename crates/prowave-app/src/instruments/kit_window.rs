//! The interface of [`prowave_studio::instruments::kit_window`].

use super::common::{hold_key, slider};
use super::sound_rows::{MICS, PIECE, ROOM};
use crate::i18n::tr;
use crate::model::Project;
use crate::UiState;
use egui::{vec2, Align2, Color32, FontId, Sense, Shape, Stroke, Ui};
use prowave_engine::drumkit::{model_names, KitPreset, KitSettings, Piece, PIECES};
pub(crate) use prowave_studio::instruments::kit_window::*;

const SIZE: egui::Vec2 = vec2(VIEW.0, VIEW.1);

fn picture(ui: &mut Ui, s: &mut UiState, ti: usize, kit: &KitSettings) {
    let (rect, response) = ui.allocate_exact_size(SIZE, Sense::click_and_drag());
    let g = ui.painter_at(rect);
    g.rect_filled(rect, 8.0, Color32::from_rgb(0x24, 0x21, 0x20));
    for piece in drawing_order() {
        let ((x, y), r, cymbal) = place(piece);
        let center = rect.min + vec2(x, y);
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
            let at = pos - rect.min;
            if let Some(piece) = piece_under((at.x, at.y)) {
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
        for row in &PIECE {
            let value = (row.at)(p);
            slider(
                ui,
                tr(row.name),
                value,
                row.min..=row.max,
                row.unit,
                row.log,
            );
        }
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
        for row in &MICS {
            let db = (row.at)(m);
            ui.vertical(|ui| {
                ui.add(
                    egui::Slider::new(db, row.min..=row.max)
                        .vertical()
                        .show_value(false),
                );
                ui.label(tr(row.name));
                ui.small(format!("{db:.0} dB"));
            });
        }
    });
    egui::Grid::new("kit_room").num_columns(2).show(ui, |ui| {
        for row in &ROOM {
            let value = (row.at)(m);
            slider(
                ui,
                tr(row.name),
                value,
                row.min..=row.max,
                row.unit,
                row.log,
            );
        }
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
