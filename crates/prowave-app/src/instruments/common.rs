//! What the instrument windows share: playing a key while the mouse holds it, file dialogs
//! and the labelled sliders.

use std::path::PathBuf;

use egui::Ui;

use crate::UiState;

/// The audio files the samplers read, and what the windows' keys do.
pub use prowave_studio::inspector::instrument::AUDIO_TYPES;
pub use prowave_studio::instruments::{hold_key, stop_key};

pub fn pick_audio() -> Option<PathBuf> {
    rfd::FileDialog::new()
        .add_filter("Audio", AUDIO_TYPES)
        .pick_file()
}

pub fn pick_audio_files() -> Vec<PathBuf> {
    rfd::FileDialog::new()
        .add_filter("Audio", AUDIO_TYPES)
        .pick_files()
        .unwrap_or_default()
}

/// Lets go of the held key when the mouse button is up.
pub fn release_keys(ctx: &egui::Context, s: &mut UiState) {
    if s.instruments.held.is_some() && !ctx.input(|i| i.pointer.primary_down()) {
        stop_key(s);
    }
}

/// One row of a two-column grid: a label (already translated) and a slider. Returns whether
/// the value moved.
pub fn slider(
    ui: &mut Ui,
    label: &str,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    suffix: &str,
    log: bool,
) -> bool {
    ui.label(label);
    let changed = ui
        .add(
            egui::Slider::new(value, range)
                .logarithmic(log)
                .suffix(suffix),
        )
        .changed();
    ui.end_row();
    changed
}
