//! The interface of [`prowave_studio::score::view`].
#[cfg(test)]
pub(crate) use prowave_studio::score::view::Staves;

use super::draw::paint;
use super::lanes::{lanes, Lane};
use super::pointer_of::{release_heard, selected_in, set_key, wheel};
use super::sheet::compose;
use super::{key_label, KEYS};
use super::{PAPER, STRIP_H};
use crate::i18n::tr;
use crate::model::Project;
use crate::piano_roll::Area;
use crate::UiState;
use egui::{pos2, vec2, FontId, Rect, Ui};

/// The strip above the staves: the key, the length of the selected note and the layout.
fn strip_ui(ui: &mut Ui, p: &mut Project, s: &mut UiState, strip: Rect, lanes: &[Lane]) {
    let mut key = p.key;
    let regions: Vec<_> = lanes.iter().map(|l| (l.ti, l.ri)).collect();
    let selected = selected_in(p, s, &regions);
    let mut resized = false;
    ui.scope_builder(
        egui::UiBuilder::new()
            .max_rect(strip.shrink2(vec2(10.0, 2.0)))
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
        |ui| {
            ui.label(tr("Key:"));
            egui::ComboBox::from_id_salt("score_key")
                .selected_text(key_label(key))
                .width(120.0)
                .show_ui(ui, |ui| {
                    for (name, _) in KEYS {
                        if ui.selectable_label(key == name, key_label(name)).clicked() {
                            key = name;
                        }
                    }
                });
            if let Some(((t, r), i)) = selected {
                ui.add_space(12.0);
                let note = &mut p.tracks[t].regions[r].notes[i];
                resized = crate::score_edit::length_popup(ui, note);
            }
            ui.add_space(12.0);
            let settings = &mut p.extras.score;
            ui.menu_button(tr("Layout"), |ui| {
                ui.checkbox(&mut settings.page_view, tr("Page View"));
                ui.checkbox(&mut settings.page_rulers, tr("Page Rulers"));
                ui.checkbox(&mut settings.instrument_names, tr("Instrument Names"));
                ui.checkbox(&mut settings.explode_polyphony, tr("Explode Polyphony"));
                ui.checkbox(&mut settings.explode_folders, tr("Explode Folders"));
            });
        },
    );
    if resized {
        p.song_rev += 1;
    }
    set_key(p, key);
}

/// Draws the score of the (not generated) region `ri` of track `ti` in `body`.
pub fn show(ui: &mut Ui, p: &mut Project, s: &mut UiState, ti: usize, ri: usize, body: Rect) {
    let g = ui.painter_at(body);
    g.rect_filled(body, 0.0, PAPER);
    let lanes = lanes(p, ti, ri);
    let strip = Rect::from_min_size(body.min, vec2(body.width(), STRIP_H));
    strip_ui(ui, p, s, strip, &lanes);
    let body = Rect::from_min_max(pos2(body.left(), strip.bottom()), body.max);
    stop_heard(ui, s);
    if ui
        .input(|i| i.pointer.hover_pos())
        .is_some_and(|pt| body.contains(pt))
    {
        let (d, m) = ui.input(|i| (i.smooth_scroll_delta, i.modifiers));
        let page_view = p.extras.score.page_view;
        wheel(&mut s.score, page_view, lanes.len(), (d.x, d.y), m.command);
    }
    let area = Area::new(body.left(), body.top(), body.width(), body.height());
    let sheet = compose(p, &mut s.score, (ti, ri), area, &mut |text, size| {
        let font = FontId::proportional(size);
        let size = g.layout_no_wrap(text.into(), font, super::INK).size();
        (size.x, size.y)
    });
    let a = sheet.score;
    let score = Rect::from_min_max(pos2(a.x, a.y), pos2(a.right(), a.bottom()));
    let gs = ui.painter_at(score);
    paint(&g, &gs, &sheet.marks);
    super::pointer::edit(ui, p, s, (ti, ri), score, &sheet.targets);
}

/// A note just added stops sounding after a moment.
fn stop_heard(ui: &mut Ui, s: &mut UiState) {
    let now = ui.input(|i| i.time);
    if release_heard(s, now) {
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(50));
    }
}
