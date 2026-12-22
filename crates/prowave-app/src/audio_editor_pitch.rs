//! The Audio Track Editor's Flex Pitch view: the notes on a pitch grid, Scale Quantize, and
//! the settings of the selected note (pitch, fine pitch, drift, vibrato, formant, gain).
use crate::flex_edit::{self, Command, FlexEdit};
use crate::i18n::{tr, trf};
use crate::model::Project;
use crate::scales::{Scale, ROOTS};
use crate::{crest, UiState};
use egui::Ui;
use prowave_engine::{DetectedNote, NoteShape};

/// The settings of `note`.
pub(crate) fn shape_of(edit: Option<&FlexEdit>, note: &DetectedNote) -> NoteShape {
    edit.and_then(|f| f.shapes.iter().find(|n| n.is_of(note.start, note.end)))
        .copied()
        .unwrap_or_else(|| NoteShape::new(note.start, note.end))
}

/// Gives `note` of region `(t, r)` the settings `shape`. Returns whether anything changed.
pub(crate) fn set_shape(
    p: &mut Project,
    (t, r): (usize, usize),
    note: &DetectedNote,
    shape: NoteShape,
) -> bool {
    let shape = shape.clamped();
    let edit = flex_edit::audio_of(p, t, r).and_then(|a| a.flex.as_ref());
    if shape_of(edit, note) == shape {
        return false;
    }
    let mode = edit.map_or(prowave_engine::FlexMode::Monophonic, |f| f.mode);
    flex_edit::set_mode(p, t, r, mode);
    let Some(f) = p.tracks[t].regions[r]
        .audio
        .as_mut()
        .and_then(|a| a.flex.as_mut())
    else {
        return false;
    };
    f.shapes.retain(|n| !n.is_of(note.start, note.end));
    if !shape.is_plain() {
        f.shapes.push(shape);
        f.shapes.sort_by(|a, b| a.start.total_cmp(&b.start));
    }
    true
}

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
            let command = Command::ScalePitch {
                root: s.audio_editor.root,
                scale: s.audio_editor.scale,
                amount: s.audio_editor.amount,
            };
            flex_edit::start(p, s, t, r, command);
        }
        ui.separator();
        let keep = flex_edit::audio_of(p, t, r)
            .and_then(|a| a.flex.as_ref())
            .map(|f| f.keep_formants);
        if let Some(mut keep) = keep {
            if ui.checkbox(&mut keep, tr("Keep Formants")).changed() {
                flex_edit::toggle_keep_formants(p, t, r);
                p.song_rev += 1;
            }
        }
        if ui.button(tr("Reset All Notes")).clicked() {
            if let Some(f) = p.tracks[t].regions[r]
                .audio
                .as_mut()
                .and_then(|a| a.flex.as_mut())
            {
                f.pitch.clear();
                f.shapes.clear();
                p.song_rev += 1;
            }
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
    let edit = flex_edit::audio_of(p, at.0, at.1).and_then(|a| a.flex.as_ref());
    let shift = edit.map_or(0.0, |f| crest::shift_of(&f.pitch, note));
    let before = shape_of(edit, note);
    let mut shape = before;
    let now = note.pitch + shift;
    // The semitones of the move, and the cents on top of them.
    let mut semitones = shift.round();
    let mut cents = ((shift - semitones) * 100.0).round();
    let was = (semitones, cents);
    let mut dragging = false;
    let mut value = |ui: &mut Ui, label: &str, v: &mut f32, lo: f32, hi: f32, unit: &str| {
        ui.label(label);
        let resp = ui.add(
            egui::DragValue::new(v)
                .range(lo..=hi)
                .speed((hi - lo) / 400.0)
                .max_decimals(1)
                .suffix(unit),
        );
        dragging |= resp.dragged();
    };
    ui.horizontal_wrapped(|ui| {
        ui.label(egui::RichText::new(crest::note_name(now.round() as i32)).strong());
        value(ui, tr("Pitch"), &mut semitones, -24.0, 24.0, " st");
        value(ui, tr("Fine Pitch"), &mut cents, -50.0, 50.0, " ct");
        let mut drift = shape.drift * 100.0;
        value(ui, tr("Pitch Drift"), &mut drift, 0.0, 400.0, " %");
        value(ui, tr("Drift In"), &mut shape.drift_in, -12.0, 12.0, " st");
        value(
            ui,
            tr("Drift Out"),
            &mut shape.drift_out,
            -12.0,
            12.0,
            " st",
        );
        let mut vibrato = shape.vibrato * 100.0;
        value(ui, tr("Vibrato"), &mut vibrato, 0.0, 400.0, " %");
        value(
            ui,
            tr("Formant Shift"),
            &mut shape.formant,
            -12.0,
            12.0,
            " st",
        );
        value(ui, tr("Note Gain"), &mut shape.gain_db, -24.0, 12.0, " dB");
        if drift != before.drift * 100.0 {
            shape.drift = drift / 100.0;
        }
        if vibrato != before.vibrato * 100.0 {
            shape.vibrato = vibrato / 100.0;
        }
        if ui.button(tr("Reset Note")).clicked() {
            (semitones, cents) = (0.0, 0.0);
            shape = NoteShape::new(note.start, note.end);
        }
    });
    let mut changed = false;
    if (semitones, cents) != was {
        changed |= crest::apply(p, at, note, semitones.round() + cents / 100.0);
    }
    if shape != before {
        changed |= set_shape(p, at, note, shape);
    }
    if changed {
        p.song_rev += 1;
    }
    s.flex.editor_dragging |= dragging;
}
