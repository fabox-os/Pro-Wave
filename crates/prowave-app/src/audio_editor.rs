//! The interface of [`prowave_studio::audio_editor`].
pub(crate) use prowave_studio::audio_editor::*;

use crate::editor_pane::{self, Pane};
use crate::flex_edit::{self, Command};
use crate::i18n::tr;
use crate::model::{Project, MAX_REGION_GAIN, MIN_REGION_GAIN};
use crate::scales::{self};
#[cfg(test)]
use crate::waker::Waker;
use crate::UiState;
use egui::Ui;
use prowave_engine::FlexMode;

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
    if s.audio_editor.key != Some(p.key) {
        s.audio_editor.key = Some(p.key);
        (s.audio_editor.root, s.audio_editor.scale) = scales::of_key(p.key);
    }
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
            s.flex.remove_later(t, r);
            s.audio_editor.view = View::Track;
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
    let now = flex_edit::audio_of(p, t, r)
        .and_then(|a| a.flex.as_ref())
        .map_or(0.5, |f| f.sensitivity);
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
        let params = &mut p.tracks[t].regions[r].params;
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
            params.gain_db = gain;
            params.reverse = reverse;
            p.song_rev += 1;
        }
        ui.separator();
        let trimmed = flex_edit::audio_of(p, t, r).is_some_and(|a| a.plays_part());
        if ui
            .add_enabled(trimmed, egui::Button::new(tr("Reset Trim")))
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
            if let Some(f) = p.tracks[t].regions[r]
                .audio
                .as_mut()
                .and_then(|a| a.flex.as_mut())
            {
                f.markers.clear();
                p.song_rev += 1;
            }
        }
        ui.separator();
        transient_controls(ui, p, s, t, r);
    });
}

/// The settings of the region's Flex mode (Logic: the Flex parameters of the Track inspector).
fn mode_settings(ui: &mut Ui, p: &mut Project, s: &mut UiState, t: usize, r: usize) {
    let Some(f) = p.tracks[t].regions[r]
        .audio
        .as_mut()
        .and_then(|a| a.flex.as_mut())
    else {
        return;
    };
    let mut params = f.params;
    let mut dragging = false;
    let mut slider = |ui: &mut Ui, label: &str, v: &mut f32, lo: f32, hi: f32, unit: &str| {
        ui.label(label);
        let resp = ui.add(
            egui::DragValue::new(v)
                .range(lo..=hi)
                .speed((hi - lo) / 200.0)
                .suffix(unit),
        );
        dragging |= resp.dragged();
    };
    let percent = |x: f32| x * 100.0;
    match f.mode {
        FlexMode::Slicing => {
            ui.checkbox(&mut params.fill_gaps, tr("Fill Gaps"));
            let mut decay = percent(params.decay);
            slider(ui, tr("Decay"), &mut decay, 0.0, 100.0, " %");
            params.decay = decay / 100.0;
            let mut length = percent(params.slice_length);
            slider(ui, tr("Slice Length"), &mut length, 10.0, 100.0, " %");
            params.slice_length = length / 100.0;
        }
        FlexMode::Rhythmic => {
            let mut length = params.loop_length * 1000.0;
            slider(ui, tr("Loop Length"), &mut length, 10.0, 500.0, " ms");
            params.loop_length = length / 1000.0;
            let mut offset = params.loop_offset * 1000.0;
            slider(ui, tr("Loop Offset"), &mut offset, 0.0, 200.0, " ms");
            params.loop_offset = offset / 1000.0;
            let mut decay = percent(params.decay);
            slider(ui, tr("Decay"), &mut decay, 0.0, 100.0, " %");
            params.decay = decay / 100.0;
        }
        FlexMode::Monophonic => {
            ui.checkbox(&mut params.percussive, tr("Percussive"));
        }
        FlexMode::Tempophone => {
            let mut grain = params.grain * 1000.0;
            slider(ui, tr("Grain Size"), &mut grain, 5.0, 250.0, " ms");
            params.grain = grain / 1000.0;
            let mut fade = percent(params.grain_crossfade);
            slider(ui, tr("Crossfade"), &mut fade, 0.0, 100.0, " %");
            params.grain_crossfade = fade / 100.0;
        }
        FlexMode::Polyphonic | FlexMode::Speed => {}
    }
    if params.clamped() != f.params {
        f.params = params.clamped();
        p.song_rev += 1;
    }
    s.flex.editor_dragging |= dragging;
}

fn quantize_menu(ui: &mut Ui, p: &Project, s: &mut UiState, t: usize, r: usize) {
    ui.menu_button(tr("Quantize"), |ui| {
        let mut chosen = None;
        for (label, grid) in [("1/4", 1.0), ("1/8", 0.5), ("1/16", 0.25), ("1/32", 0.125)] {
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
