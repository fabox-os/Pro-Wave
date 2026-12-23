//! The interface of [`prowave_studio::instruments::pad_quick`].
pub(crate) use prowave_studio::instruments::pad_quick::*;

use super::common::slider;
use super::quick_window::{self, Host, View};
use crate::drum_kit::pad_sampler;
use crate::i18n::{tr, trf};
use crate::model::Project;
use crate::UiState;
use prowave_engine::drum_machine::{PadKind, PADS};
#[cfg(test)]
use std::path::Path;
use std::path::PathBuf;

/// Opens the window of pad `pad` of the Drum Machine on track `ti`.
pub fn open(s: &mut UiState, ti: usize, pad: usize) {
    s.instruments.pad_quick = Some((ti, pad.min(PADS - 1)));
    s.instruments.pad_quick_view = View::default();
    s.instruments.error = None;
}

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
    let current = shown
        .sampler
        .clone()
        .filter(|_| shown.settings.kind == PadKind::Sample)
        .unwrap_or_else(|| Box::new(pad_sampler(pad, PathBuf::new())));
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
    // A file loaded or recorded in this frame, or slices spread, have already changed the kit.
    if p.tracks[ti].drums.as_ref() == Some(&kit) {
        let mut edited = kit.clone();
        let target = &mut edited.pads[pad];
        target.settings.tune = tune;
        if next != current {
            target.sampler = Some(next);
        }
        if edited != kit {
            p.set_drums(ti, edited);
        }
    }
    if !open {
        quick_window::finish_recording(p, s, host);
        s.instruments.pad_quick = None;
    }
}

#[cfg(test)]
mod tests;
