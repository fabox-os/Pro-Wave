//! The interface of [`prowave_studio::transform_ui`].
pub(crate) use prowave_studio::transform_ui::*;

use crate::i18n::tr;
use crate::model::Project;
#[cfg(test)]
use crate::transform::{ChannelOp, LengthOp, PitchOp, PositionOp, VelocityOp};
use crate::transform::{Preset, Transform};
use crate::transform_presets::MOST_NAME;
use crate::UiState;
use egui::{ComboBox, DragValue, Ui};
use prowave_studio::transform_fields::{Field, Figure};

/// A box of `names` that picks one; returns the index when it changed.
fn pick(ui: &mut Ui, id: &str, names: &[&str], current: usize) -> Option<usize> {
    let mut picked = None;
    ComboBox::from_id_salt(id)
        .selected_text(names[current.min(names.len() - 1)])
        .width(96.0)
        .show_ui(ui, |ui| {
            for (i, name) in names.iter().enumerate() {
                if ui.selectable_label(i == current, *name).clicked() && i != current {
                    picked = Some(i);
                }
            }
        });
    picked
}

/// The box of one figure of an operation; returns its new value.
fn figure_box(ui: &mut Ui, figure: &Figure) -> Option<f32> {
    let (min, max) = (figure.min, figure.max);
    let suffix = figure.suffix.clone();
    if figure.whole {
        let mut v = figure.value as i32;
        let drag = DragValue::new(&mut v).range(min as i32..=max as i32);
        ui.add(drag.suffix(suffix)).changed().then_some(v as f32)
    } else {
        let mut v = figure.value;
        let drag = DragValue::new(&mut v)
            .range(min..=max)
            .speed(figure.speed)
            .suffix(suffix);
        ui.add(drag).changed().then_some(v)
    }
}

/// What is done to one field of the notes: the operation and its figures.
fn operation_row(ui: &mut Ui, t: &mut Transform, field: Field) {
    ui.horizontal(|ui| {
        ui.label(field.label());
        let id = format!("tf_{field:?}");
        if let Some(i) = pick(ui, &id, &field.operations(), field.operation(t)) {
            field.choose(t, i);
        }
        for (i, figure) in field.figures(t).iter().enumerate() {
            if let Some(words) = figure.before {
                ui.label(words);
            }
            if let Some(value) = figure_box(ui, figure) {
                field.set_figure(t, i, value);
            }
        }
    });
}

/// The two ends of the range a note must be in.
fn range_row(ui: &mut Ui, t: &mut Transform, field: Field) {
    let (lo, hi) = field.range(t);
    let (min, max) = field.bounds();
    ui.horizontal(|ui| {
        ui.label(field.label());
        for (upper, value) in [(false, lo), (true, hi)] {
            if upper {
                ui.label(tr("to"));
            }
            let figure = Figure {
                value,
                min,
                max,
                speed: 1.0,
                whole: field.whole_range(),
                suffix: String::new(),
                before: None,
            };
            if let Some(value) = figure_box(ui, &figure) {
                field.set_range(t, upper, value);
            }
        }
    });
}

/// The egui window's rows, in its order.
const ROWS: [Field; 5] = [
    Field::Pitch,
    Field::Velocity,
    Field::Length,
    Field::Position,
    Field::Channel,
];

/// Your own presets: press one to use it, save the settings shown under a name.
fn own_presets(ui: &mut Ui, view: &mut TransformView) {
    view.own.load();
    let mut remove = None;
    ui.horizontal_wrapped(|ui| {
        ui.label(tr("My Presets:"));
        for (i, preset) in view.own.list.iter().enumerate() {
            if ui.button(&preset.name).clicked() {
                view.t = preset.t;
            }
            if ui.small_button("×").clicked() {
                remove = Some(i);
            }
        }
    });
    if let Some(i) = remove {
        view.own.delete(i);
    }
    ui.horizontal(|ui| {
        ui.add(
            egui::TextEdit::singleline(&mut view.name)
                .char_limit(MOST_NAME)
                .desired_width(140.0)
                .hint_text(tr("Preset name")),
        );
        if ui.button(tr("Save Preset")).clicked() {
            view.own.save(&view.name, view.t);
        }
    });
}

/// Draws the window when it is open.
pub fn show(ctx: &egui::Context, p: &mut Project, s: &mut UiState) {
    if !s.transform.open {
        return;
    }
    let target = target(p, s);
    let (mut open, mut run) = (true, false);
    egui::Window::new(tr("MIDI Transform"))
        .id(egui::Id::unique("transform_window"))
        .open(&mut open)
        .resizable(false)
        .show(ctx, |ui| {
            if target.is_none() {
                ui.label(tr("Select an ordinary MIDI region to transform its notes"));
                return;
            }
            ui.horizontal(|ui| {
                ui.label(tr("Presets:"));
                let shown = Preset::ALL
                    .into_iter()
                    .find(|p| p.transform() == s.transform.t);
                ComboBox::from_id_salt("tf_presets")
                    .selected_text(shown.map_or("—", preset_name))
                    .width(160.0)
                    .height(420.0)
                    .show_ui(ui, |ui| {
                        for preset in Preset::ALL {
                            let on = shown == Some(preset);
                            if ui.selectable_label(on, preset_name(preset)).clicked() {
                                s.transform.t = preset.transform();
                            }
                        }
                    });
            });
            own_presets(ui, &mut s.transform);
            ui.separator();
            ui.strong(tr("Notes that match"));
            for field in ROWS {
                range_row(ui, &mut s.transform.t, field);
            }
            ui.separator();
            ui.strong(tr("What is done to them"));
            for field in ROWS {
                operation_row(ui, &mut s.transform.t, field);
            }
            ui.separator();
            ui.label(scope_text(s));
            if ui.button(tr("Apply")).clicked() {
                run = true;
            }
        });
    if run {
        if let Some((ti, ri)) = target {
            apply_to(p, s, ti, ri);
        }
    }
    if !open {
        s.transform.open = false;
    }
}

#[cfg(test)]
#[path = "transform_ui_tests.rs"]
mod tests;
