//! What the instrument windows share: playing a key while the mouse holds it, file dialogs
//! and the labelled sliders.

use std::path::PathBuf;

use egui::Ui;

use crate::piano_roll::Audition;
use crate::UiState;

/// The audio files the samplers read.
pub const AUDIO_TYPES: &[&str] = &["wav", "aif", "aiff", "flac", "ogg", "mp3", "caf", "m4a"];

/// Whether `path` names a file the samplers can decode, by its extension.
pub fn is_audio(path: &std::path::Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| AUDIO_TYPES.iter().any(|a| a.eq_ignore_ascii_case(e)))
}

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

/// Plays `key` on track `track` until the mouse button comes up (see [`release_keys`]).
pub fn hold_key(s: &mut UiState, track: usize, key: u8, vel: u8) {
    if s.instruments.held == Some(key) {
        return;
    }
    stop_key(s);
    s.instruments.held = Some(key);
    s.audition.push(Audition::On {
        pitch: key,
        vel,
        track: track.min(usize::from(u16::MAX)) as u16,
    });
}

/// Ends the key being held, if any.
pub fn stop_key(s: &mut UiState) {
    if let Some(key) = s.instruments.held.take() {
        s.audition.push(Audition::Off { pitch: key });
    }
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
