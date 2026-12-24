//! The Audio Track Editor's Flex Pitch view: the notes on a pitch grid, Scale Quantize, and
//! the settings of the selected note (pitch, fine pitch, drift, vibrato, formant, gain).
use crate::flex_edit::{self};
use crate::i18n::{tr, trf};
use crate::model::Project;
use crate::scales::{Scale, ROOTS};
use crate::{crest, UiState};
use egui::Ui;
use prowave_engine::DetectedNote;
use prowave_studio::audio_editor::pitch::{self, Figure};

pub(crate) fn show(ui: &mut Ui, p: &mut Project, s: &mut UiState, t: usize, r: usize) {
    scale_controls(ui, p, s, t, r);
    crest::request_notes(p, s, (t, r));
    let Some(a) = flex_edit::audio_of(p, t, r) else {
        return;
    };
    let path = flex_edit::recording_path(a).to_path_buf();
    let notes = match s.crest.notes_of((t, r), &path) {
        Some(Ok(notes)) => crest::placed_notes(notes, a.flex.as_ref()),
        Some(Err(e)) => {
            ui.label(trf("Flex: {}", &[e]));
            return;
        }
        None => {
            ui.label(tr("Flex: analysing…"));
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(100));
            return;
        }
    };
    let pitch = a.flex.as_ref().map(|f| f.pitch.clone()).unwrap_or_default();
    if let Some(note) = s.audio_editor.selected_note.and_then(|i| notes.get(i)) {
        note_controls(ui, p, s, (t, r), note);
    } else {
        ui.label(tr("Click a note to edit it; drag it to change its pitch."));
    }
    let end = notes.iter().map(|n| n.end).fold(1.0, f64::max);
    let visible = ui.available_width().max(50.0);
    let width = if s.audio_editor.zoom > 0.0 {
        ((end * f64::from(s.audio_editor.zoom)) as f32).clamp(visible, 100_000.0)
    } else {
        visible - 12.0
    };
    let mut drag = s.crest.take_drag();
    let mut selected = s.audio_editor.selected_note;
    let changed = egui::ScrollArea::both()
        .auto_shrink(false)
        .show(ui, |ui| {
            ui.push_id(("audio_editor_pitch", t, r), |ui| {
                crest::canvas(
                    ui,
                    p,
                    &mut drag,
                    (t, r),
                    &notes,
                    &pitch,
                    width,
                    &mut selected,
                )
            })
            .inner
        })
        .inner;
    s.crest.put_drag(drag);
    s.audio_editor.selected_note = selected;
    if changed {
        p.song_rev += 1;
    }
}

/// Root, scale and strength of Scale Quantize.
fn scale_controls(ui: &mut Ui, p: &mut Project, s: &mut UiState, t: usize, r: usize) {
    ui.horizontal(|ui| {
        ui.label(tr("Scale Quantize"));
        egui::ComboBox::from_id_salt("audio_editor_root")
            .width(50.0)
            .selected_text(ROOTS[usize::from(s.audio_editor.root % 12)])
            .show_ui(ui, |ui| {
                for (i, name) in (0u8..).zip(ROOTS) {
                    ui.selectable_value(&mut s.audio_editor.root, i, name);
                }
            });
        egui::ComboBox::from_id_salt("audio_editor_scale")
            .selected_text(s.audio_editor.scale.label())
            .show_ui(ui, |ui| {
                for scale in Scale::ALL {
                    ui.selectable_value(&mut s.audio_editor.scale, scale, scale.label());
                }
            });
        ui.add(
            egui::DragValue::new(&mut s.audio_editor.amount)
                .range(0..=100)
                .suffix(" %"),
        );
        if ui.button(tr("Correct Pitch to Scale")).clicked() {
            pitch::correct(p, s, (t, r));
        }
        ui.separator();
        let keep = flex_edit::audio_of(p, t, r)
            .and_then(|a| a.flex.as_ref())
            .map(|f| f.keep_formants);
        if let Some(mut keep) = keep {
            if ui.checkbox(&mut keep, tr("Keep Formants")).changed() {
                pitch::set_keep_formants(p, (t, r), keep);
            }
        }
        if ui.button(tr("Reset All Notes")).clicked() {
            pitch::reset_all(p, (t, r));
        }
    });
}

/// The settings of the selected note.
fn note_controls(
    ui: &mut Ui,
    p: &mut Project,
    s: &mut UiState,
    at: (usize, usize),
    note: &DetectedNote,
) {
    let was = pitch::figures(p, at, note);
    let mut now = was;
    let mut reset = false;
    let mut dragging = false;
    ui.horizontal_wrapped(|ui| {
        let name = crest::note_name(pitch::pitch_of(p, at, note).round() as i32);
        ui.label(egui::RichText::new(name).strong());
        for figure in Figure::ALL {
            let (lo, hi) = figure.range();
            let mut v = now.get(figure);
            ui.label(figure.label());
            let resp = ui.add(
                egui::DragValue::new(&mut v)
                    .range(lo..=hi)
                    .speed((hi - lo) / 400.0)
                    .max_decimals(1)
                    .suffix(figure.unit()),
            );
            dragging |= resp.dragged();
            if v != now.get(figure) {
                now.put(figure, v);
            }
        }
        reset = ui.button(tr("Reset Note")).clicked();
    });
    if reset {
        pitch::reset_note(p, at, note);
    } else {
        pitch::set_figures(p, at, note, was, now);
    }
    s.flex.editor_dragging |= dragging;
}
