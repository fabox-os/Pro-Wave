//! The interface of [`prowave_studio::audio_editor`].
pub(crate) use prowave_studio::audio_editor::*;

use crate::editor_pane::{self, Pane};
use crate::flex_edit::{self, Command};
use crate::i18n::tr;
use crate::model::{Project, MAX_REGION_GAIN, MIN_REGION_GAIN};
#[cfg(test)]
use crate::waker::Waker;
use crate::UiState;
use egui::Ui;
use prowave_engine::FlexMode;
use prowave_studio::audio_editor::flex_settings;

/// The entries' window and per-frame work.
pub(crate) fn frame(ctx: &egui::Context, p: &mut Project, s: &mut UiState) {
    editor_pane::window(ctx, p, s, Pane::AudioEditor);
    // A drag that ended without the editor seeing it (it was closed) is over too.
    if !ctx.input(|i| i.pointer.any_down()) {
        s.flex.editor_dragging = false;
        s.audio_editor.drag = None;
    }
}

pub(crate) mod file_ops;

pub(crate) fn draw(ui: &mut Ui, p: &mut Project, s: &mut UiState) {
    let Some((t, r)) = target(p, s) else {
        editor_pane::empty(ui, tr("Select an audio region to edit it."), None);
        return;
    };
    follow_key(p, s);
    egui::Frame::new().inner_margin(6).show(ui, |ui| {
        toolbar(ui, p, s, t, r);
        match s.audio_editor.view {
            View::Track => {
                track_controls(ui, p, s, t, r);
                crate::audio_editor_wave::canvas(ui, p, s, t, r);
            }
            View::FlexTime => {
                time_controls(ui, p, s, t, r);
                crate::audio_editor_wave::canvas(ui, p, s, t, r);
            }
            View::FlexPitch => crate::audio_editor_pitch::show(ui, p, s, t, r),
        }
    });
}

fn toolbar(ui: &mut Ui, p: &mut Project, s: &mut UiState, t: usize, r: usize) {
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(&p.tracks[t].regions[r].name).strong());
        ui.separator();
        for (view, label) in [
            (View::Track, tr("Track")),
            (View::FlexTime, tr("Flex Time")),
            (View::FlexPitch, tr("Flex Pitch")),
        ] {
            if ui
                .selectable_label(s.audio_editor.view == view, label)
                .clicked()
            {
                set_view(p, s, (t, r), view);
            }
        }
        if mode_of(p, t, r).is_some() && ui.button(tr("Remove Flex Edits")).clicked() {
            remove_flex(s, (t, r));
        }
        ui.separator();
        ui.label(tr("Zoom"));
        ui.add(
            egui::Slider::new(&mut s.audio_editor.zoom, 0.0..=2000.0)
                .logarithmic(true)
                .show_value(false),
        );
    });
}

/// The transient marker tools, in the Track and Flex Time views.
fn transient_controls(ui: &mut Ui, p: &mut Project, s: &mut UiState, t: usize, r: usize) {
    if ui
        .selectable_label(s.audio_editor.edit_transients, tr("Edit Transients"))
        .clicked()
    {
        s.audio_editor.edit_transients = !s.audio_editor.edit_transients;
    }
    let now = sensitivity(p, (t, r));
    for (label, step) in [("−", -0.1f32), ("+", 0.1)] {
        if ui.small_button(label).clicked() {
            set_sensitivity(p, (t, r), now + step);
        }
    }
    ui.label(tr("Transients"));
}

fn track_controls(ui: &mut Ui, p: &mut Project, s: &mut UiState, t: usize, r: usize) {
    ui.horizontal(|ui| {
        ui.label(tr("Gain:"));
        let params = &p.tracks[t].regions[r].params;
        let mut gain = params.gain_db;
        let resp = ui.add(
            egui::DragValue::new(&mut gain)
                .range(MIN_REGION_GAIN..=MAX_REGION_GAIN)
                .speed(0.1)
                .suffix(" dB"),
        );
        let mut reverse = params.reverse;
        let turned = ui.checkbox(&mut reverse, tr("Reverse")).changed();
        if resp.changed() || turned {
            set_gain_reverse(p, (t, r), gain, reverse);
        }
        ui.separator();
        if ui
            .add_enabled(trimmed(p, (t, r)), egui::Button::new(tr("Reset Trim")))
            .clicked()
        {
            crate::audio_editor_wave::trim(p, (t, r), 0.0, f64::MAX);
        }
        ui.separator();
        transient_controls(ui, p, s, t, r);
    });
}

fn time_controls(ui: &mut Ui, p: &mut Project, s: &mut UiState, t: usize, r: usize) {
    let Some(mode) = mode_of(p, t, r) else {
        // Removed since the view was chosen.
        s.audio_editor.view = View::Track;
        return;
    };
    ui.horizontal_wrapped(|ui| {
        egui::ComboBox::from_id_salt("audio_editor_mode")
            .selected_text(flex_edit::mode_label(mode))
            .show_ui(ui, |ui| {
                for m in FlexMode::ALL {
                    if ui
                        .selectable_label(m == mode, flex_edit::mode_label(m))
                        .clicked()
                    {
                        flex_edit::set_mode(p, t, r, m);
                    }
                }
            });
        mode_settings(ui, p, s, t, r);
        ui.separator();
        quantize_menu(ui, p, s, t, r);
        if ui.button(tr("Make Groove Template")).clicked() {
            flex_edit::start(p, s, t, r, Command::MakeGroove);
        }
        if ui.button(tr("Reset Markers")).clicked() {
            reset_markers(p, (t, r));
        }
        ui.separator();
        transient_controls(ui, p, s, t, r);
    });
}

/// The settings of the region's Flex mode (Logic: the Flex parameters of the Track inspector).
fn mode_settings(ui: &mut Ui, p: &mut Project, s: &mut UiState, t: usize, r: usize) {
    let Some((mode, mut params)) = flex_settings::params(p, (t, r)) else {
        return;
    };
    let mut dragging = false;
    for &setting in flex_settings::of(mode) {
        let mut shown = setting.get(&params);
        if setting.switch() {
            let mut on = shown > 0.5;
            ui.checkbox(&mut on, setting.label());
            shown = f32::from(u8::from(on));
        } else {
            let (lo, hi) = setting.range();
            ui.label(setting.label());
            let resp = ui.add(
                egui::DragValue::new(&mut shown)
                    .range(lo..=hi)
                    .speed((hi - lo) / 200.0)
                    .suffix(setting.unit()),
            );
            dragging |= resp.dragged();
        }
        if shown != setting.get(&params) {
            setting.put(&mut params, shown);
        }
    }
    flex_settings::set(p, (t, r), params);
    s.flex.editor_dragging |= dragging;
}

fn quantize_menu(ui: &mut Ui, p: &Project, s: &mut UiState, t: usize, r: usize) {
    ui.menu_button(tr("Quantize"), |ui| {
        let mut chosen = None;
        for (label, grid) in QUANTIZE_GRIDS {
            if ui.button(label).clicked() {
                chosen = Some(Command::Quantize { grid });
            }
        }
        ui.separator();
        let has_groove = crate::groove::groove_track(p).is_some();
        if ui
            .add_enabled(has_groove, egui::Button::new(tr("Groove Track")))
            .clicked()
        {
            chosen = Some(Command::QuantizeGroove(None));
        }
        for (i, g) in p.groove_templates.iter().enumerate() {
            if ui.button(&g.name).clicked() {
                chosen = Some(Command::QuantizeGroove(Some(i)));
            }
        }
        if let Some(command) = chosen {
            flex_edit::start(p, s, t, r, command);
            ui.close();
        }
    });
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
#[path = "audio_editor_tests.rs"]
mod tests;
