//! The interface of [`prowave_studio::instruments`].
pub(crate) use prowave_studio::instruments::*;

pub mod common;
mod kit_window;
mod map_view;
pub mod pad_quick;
mod quick_slicing;
mod quick_wave;
mod quick_window;
pub(crate) use quick_window::load as load_quick;
mod sampler_window;
mod synth_ui;
pub mod waveform;
mod zone_ui;
use crate::model::Project;
#[cfg(test)]
use crate::model::SamplerUse;
#[cfg(test)]
use crate::sampler_load::SamplerSource;
use crate::UiState;
pub(crate) use prowave_document::instruments::{import, mapping, patch, quick};
use std::path::Path;
#[cfg(test)]
pub use zone_ui::LOOP_NAMES;

/// Draws the open windows and lets go of held keys.
pub(crate) fn show(ctx: &egui::Context, p: &mut Project, s: &mut UiState) {
    sampler_window::show(ctx, p, s);
    quick_window::show(ctx, p, s);
    pad_quick::show(ctx, p, s);
    kit_window::show(ctx, p, s);
    common::release_keys(ctx, s);
}

/// Hands the files dropped on the program in this frame to the open instrument window and
/// returns those it does not take.
pub fn take_drops(
    ctx: &egui::Context,
    p: &mut Project,
    s: &mut UiState,
) -> Vec<std::path::PathBuf> {
    let dropped: Vec<std::path::PathBuf> = ctx.input(|i| {
        i.raw
            .dropped_files
            .iter()
            .map(|f| f.path().to_path_buf())
            .collect()
    });
    dropped
        .into_iter()
        .filter(|path| !drop_file(p, s, path))
        .collect()
}

/// A file dropped on the program while an instrument window is open goes into that
/// instrument. Returns whether it was taken (otherwise it is imported as usual).
pub fn drop_file(p: &mut Project, s: &mut UiState, path: &Path) -> bool {
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    if ext == patch::EXTENSION {
        let ti = s.instruments.sampler.unwrap_or(p.selected_track);
        let midi = p
            .tracks
            .get(ti)
            .is_some_and(|t| t.kind == crate::model::TrackKind::Instrument);
        if midi {
            match patch::load(path) {
                Ok(sampler) => {
                    set_sampler(p, ti, sampler);
                    open_sampler(p, s, ti);
                }
                Err(e) => s.status = Some(e),
            }
        }
        return midi;
    }
    if let Some((ti, pad)) = s.instruments.pad_quick.filter(|_| common::is_audio(path)) {
        pad_quick::load(p, s, ti, pad, path);
        return true;
    }
    if let Some(ti) = s.instruments.quick.filter(|_| common::is_audio(path)) {
        quick_window::load(p, s, ti, path);
        return true;
    }
    if let Some(ti) = s.instruments.sampler {
        return sampler_window::drop_file(p, s, ti, path, &ext);
    }
    if let Some(ti) = s.show_drum_machine.filter(|_| common::is_audio(path)) {
        return crate::drum_machine_ui::drop_sample(p, s, ti, path);
    }
    false
}

#[cfg(test)]
mod tests;
