//! The interface of [`prowave_studio::instruments::pad_quick`].
pub(crate) use prowave_studio::instruments::pad_quick::*;

use super::common::slider;
use super::quick_window::{self, Host};
use crate::i18n::{tr, trf};
use crate::model::Project;
use crate::UiState;
#[cfg(test)]
use prowave_engine::drum_machine::PadKind;
#[cfg(test)]
use std::path::Path;

pub fn show(ctx: &egui::Context, p: &mut Project, s: &mut UiState) {
    let Some((ti, pad)) = s.instruments.pad_quick else {
        return;
    };
    let Some(kit) = p.tracks.get(ti).and_then(|t| t.drums.clone()) else {
        s.instruments.pad_quick_view.recording = None;
        s.instruments.pad_quick = None;
        return;
    };
    let Some(shown) = kit.pads.get(pad) else {
        return;
    };
    let current = sampler_of(&kit, pad);
    let mut next = current.clone();
    let mut tune = shown.settings.tune;
    let mut open = true;
    let title = format!(
        "{} · {} · {}",
        tr("Quick Sampler"),
        p.tracks[ti].name,
        trf("Pad {}: {}", &[&(pad + 1).to_string(), &kit.pad_label(pad)])
    );
    let host = Host::Pad { track: ti, pad };
    egui::Window::new(title)
        .id(egui::Id::unique("pad_quick_window"))
        .open(&mut open)
        .resizable(false)
        .show(ctx, |ui| {
            quick_window::scrolled(ui, |ui| {
                egui::Grid::new("pad_quick_tune")
                    .num_columns(2)
                    .show(ui, |ui| {
                        slider(ui, tr("Tune"), &mut tune, -12.0..=12.0, " st", false);
                    });
                quick_window::body(ui, p, s, host, &mut next);
            });
        });
    keep(p, ti, pad, &kit, &current, &next, tune);
    if !open {
        quick_window::finish_recording(p, s, host);
        s.instruments.pad_quick = None;
    }
}

#[cfg(test)]
mod tests;
