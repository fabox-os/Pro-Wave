//! The interface of [`prowave_studio::instruments`].
pub(crate) use prowave_studio::instruments::*;

pub mod common;
mod kit_window;
mod map_view;
pub mod pad_quick;
mod quick_slicing;
mod quick_wave;
mod quick_window;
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
pub(crate) use prowave_document::instruments::{mapping, patch, quick};
#[cfg(test)]
pub use prowave_studio::instruments::zone_view::LOOP_NAMES;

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

#[cfg(test)]
mod tests;
