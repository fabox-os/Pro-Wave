//! The interface of [`prowave_studio::ripplegrid`].
pub(crate) use prowave_studio::ripplegrid::*;

use crate::drum_kit::DrumsUse;
use crate::egui_edge::ToColor32;
use crate::i18n::tr;
use crate::model::Project;
use crate::UiState;
use egui::{pos2, vec2, Color32, Rect, Sense, Stroke, StrokeKind};
use prowave_engine::drum_machine::BANK;

/// Once per frame: draws the window while it is open.
pub fn show(ctx: &egui::Context, p: &mut Project, s: &mut UiState) {
    if !s.ripple.open {
        return;
    }
    let ti = p.selected_track;
    let mut open = true;
    egui::Window::new("Ripplegrid")
        .id(egui::Id::unique("ripplegrid_window"))
        .open(&mut open)
        .resizable(false)
        .show(ctx, |ui| {
            let kit = p.tracks.get(ti).and_then(|t| t.drums.clone());
            match kit {
                None => no_drum_machine(ui, p),
                Some(kit) => grid(ui, ctx, p, s, &kit),
            }
        });
    if !open {
        s.ripple.open = false;
        s.ripple.paint = None;
    }
}

/// The track has no Drum Machine: offers to make it one.
fn no_drum_machine(ui: &mut egui::Ui, p: &mut Project) {
    ui.add_enabled_ui(can_make_drums(p), |ui| {
        if ui.button(tr("Drum Machine")).clicked() {
            make_drums(p);
        }
    });
}

/// The step counts, then one row of steps for each pad.
fn grid(ui: &mut egui::Ui, ctx: &egui::Context, p: &mut Project, s: &mut UiState, kit: &DrumsUse) {
    ui.horizontal(|ui| {
        for n in STEP_COUNTS {
            ui.selectable_value(&mut s.ripple.steps, n, n.to_string());
        }
        ui.separator();
        for (bank, range) in banks().into_iter().enumerate() {
            ui.selectable_value(&mut s.ripple.bank, bank, range);
        }
    });
    let (first, steps) = shown(&s.ripple);
    let selected = s.tracks.selected;
    let playing_step = playing_step(p, selected, steps);
    if playing_step.is_some() {
        crate::redraw::next_frame(ctx);
    }

    let width = LABEL_W + steps_width(steps);
    let height = BANK as f32 * (CELL_H + GAP);
    let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    let g = ui.painter_at(rect);
    let cell_rect = |pad: usize, k: usize| {
        let x = rect.left() + LABEL_W + step_x(k);
        let y = rect.top() + (pad - first) as f32 * (CELL_H + GAP);
        Rect::from_min_size(pos2(x, y), vec2(CELL_W, CELL_H))
    };
    let pointer = ui.input(|i| i.pointer.interact_pos());
    let hovered = pointer.and_then(|pos| {
        (first..first + BANK)
            .flat_map(|pad| (0..steps).map(move |k| (pad, k)))
            .find(|&(pad, k)| cell_rect(pad, k).contains(pos))
    });
    let notes = notes(p, selected);
    for pad in first..first + BANK {
        let y = rect.top() + (pad - first) as f32 * (CELL_H + GAP);
        g.text(
            pos2(rect.left() + 4.0, y + CELL_H / 2.0),
            egui::Align2::LEFT_CENTER,
            kit.pad_label(pad),
            egui::FontId::proportional(12.0),
            ui.visuals().text_color(),
        );
        for k in 0..steps {
            let r = cell_rect(pad, k);
            let on = note_at(notes, pad, k).map(|i| notes[i].vel);
            let beat_col = k % 4 == 0;
            let base = if beat_col {
                Color32::from_gray(0x44)
            } else {
                Color32::from_gray(0x36)
            };
            let colour = match on {
                Some(vel) => crate::piano_color::velocity_color(vel).color32(),
                None => base,
            };
            g.rect_filled(r, 3.0, colour);
            if playing_step == Some(k) {
                g.rect_stroke(r, 3.0, Stroke::new(1.5, Color32::WHITE), StrokeKind::Inside);
            }
        }
    }
    let lit = hovered.is_some_and(|(pad, k)| note_at(notes, pad, k).is_some());

    // The mouse: press on a step switches it, and dragging paints the same way.
    let (pressed, down) = ui.input(|i| (i.pointer.primary_pressed(), i.pointer.primary_down()));
    if !down {
        release(p, s);
    }
    if let Some(cell) = hovered {
        if pressed {
            press(p, s, cell);
        } else if down {
            paint(p, s, cell);
        }
        // The wheel over a lit step changes its velocity.
        let by = ui.input(|i| i.smooth_scroll_delta.y);
        if lit && by != 0.0 {
            wheel(p, s, cell, by);
        }
    }
}
