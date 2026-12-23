//! The interface of [`prowave_studio::ripplegrid`].
pub(crate) use prowave_studio::ripplegrid::*;

use crate::drum_kit::DrumsUse;
use crate::egui_edge::ToColor32;
use crate::i18n::tr;
use crate::model::{Note, Project, TrackKind};
use crate::UiState;
use egui::{pos2, vec2, Color32, Rect, Sense, Stroke, StrokeKind};
use prowave_engine::drum_machine::{BANK, PADS};

const CELL_H: f32 = 22.0;
const LABEL_W: f32 = 96.0;
/// The step counts the grid can show.
const STEP_COUNTS: [usize; 3] = [16, 32, 64];

/// Once per frame: draws the window while it is open.
pub fn show(ctx: &egui::Context, p: &mut Project, s: &mut UiState) {
    if !s.ripple.open {
        return;
    }
    let ti = p.selected_track;
    let mut open = true;
    let selected = s.tracks.selected;
    egui::Window::new("Ripplegrid")
        .id(egui::Id::unique("ripplegrid_window"))
        .open(&mut open)
        .resizable(false)
        .show(ctx, |ui| {
            let kit = p.tracks.get(ti).and_then(|t| t.drums.clone());
            match kit {
                None => no_drum_machine(ui, p, ti),
                Some(kit) => grid(ui, ctx, p, s, ti, &kit, selected),
            }
        });
    if !open {
        s.ripple.open = false;
        s.ripple.paint = None;
    }
}

/// The track has no Drum Machine: offers to make it one.
fn no_drum_machine(ui: &mut egui::Ui, p: &mut Project, ti: usize) {
    let can = p
        .tracks
        .get(ti)
        .is_some_and(|t| t.kind == TrackKind::Instrument);
    ui.add_enabled_ui(can, |ui| {
        if ui.button(tr("Drum Machine")).clicked() {
            if let Some(t) = p.tracks.get_mut(ti) {
                crate::instruments::clear(t);
                t.drums = Some(DrumsUse::new());
            }
        }
    });
}

/// The step counts, then one row of steps for each pad.
fn grid(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    p: &mut Project,
    s: &mut UiState,
    ti: usize,
    kit: &DrumsUse,
    selected: Option<(usize, usize)>,
) {
    ui.horizontal(|ui| {
        for n in STEP_COUNTS {
            ui.selectable_value(&mut s.ripple.steps, n, n.to_string());
        }
        ui.separator();
        for bank in 0..PADS / BANK {
            let range = format!("{}–{}", bank * BANK + 1, (bank + 1) * BANK);
            ui.selectable_value(&mut s.ripple.bank, bank, range);
        }
    });
    let first = s.ripple.bank.min(PADS / BANK - 1) * BANK;
    let steps = s.ripple.steps.clamp(16, 64);
    let region = find_region(p, ti, selected);
    let notes: Vec<Note> = region
        .and_then(|ri| p.tracks[ti].regions.get(ri))
        .map(|r| r.notes.clone())
        .unwrap_or_default();
    // The playhead, as a step of the region.
    let playing_step = region.filter(|_| p.playing).and_then(|ri| {
        let r = p.tracks[ti].regions.get(ri)?;
        let at = (p.position_beats - p.region_start_beats(r)) as f32 / STEP;
        (at >= 0.0 && at < steps as f32).then_some(at as usize)
    });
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
            let on = note_at(&notes, pad, k).map(|i| notes[i].vel);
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

    // The mouse: press on a step switches it, and dragging paints the same way.
    let (pressed, down) = ui.input(|i| (i.pointer.primary_pressed(), i.pointer.primary_down()));
    if !down {
        if s.ripple.dirty {
            s.ripple.dirty = false;
            p.song_rev += 1;
        }
        s.ripple.paint = None;
    }
    if let Some((pad, k)) = hovered {
        let lit = note_at(&notes, pad, k).is_some();
        if pressed {
            s.ripple.paint = Some((!lit, (usize::MAX, usize::MAX)));
        }
        if let (true, Some((on, last))) = (down, s.ripple.paint) {
            if last != (pad, k) {
                s.ripple.paint = Some((on, (pad, k)));
                edit(p, s, ti, region, steps, pad, k, on);
            }
        }
        // The wheel over a lit step changes its velocity.
        let wheel = ui.input(|i| i.smooth_scroll_delta.y);
        if lit && wheel != 0.0 {
            if let Some(r) = region.and_then(|ri| p.tracks[ti].regions.get_mut(ri)) {
                if let Some(i) = note_at(&r.notes, pad, k) {
                    let v = i32::from(r.notes[i].vel) + (wheel / 4.0).round() as i32;
                    r.notes[i].vel = v.clamp(1, 127) as u8;
                    s.ripple.dirty = true;
                }
            }
        }
    }
}

/// Switches a step on or off, making the region first when the track has none.
#[allow(clippy::too_many_arguments)]
fn edit(
    p: &mut Project,
    s: &mut UiState,
    ti: usize,
    region: Option<usize>,
    steps: usize,
    pad: usize,
    k: usize,
    on: bool,
) {
    let ri = match region {
        Some(ri) => ri,
        None if on => match p.add_empty_region(ti, 1.0) {
            Some(ri) => ri,
            None => return,
        },
        None => return,
    };
    if on {
        fit_region(p, ti, ri, steps);
    }
    if let Some(r) = p.tracks.get_mut(ti).and_then(|t| t.regions.get_mut(ri)) {
        if set_step(&mut r.notes, pad, k, on) {
            s.ripple.dirty = true;
        }
    }
}
