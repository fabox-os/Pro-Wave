//! The interface of [`prowave_studio::instruments::quick_slicing`].
pub(crate) use prowave_studio::instruments::quick_slicing::*;

use super::common::hold_key;
#[cfg(test)]
use super::quick::QuickMode;
use super::quick::{slice_at_beats, slice_at_transients, QuickDef};
use super::quick_window::Host;
use super::waveform::Wave;
#[cfg(test)]
use crate::drum_kit::DrumsUse;
use crate::drum_machine_ui::key_name;
use crate::i18n::{tr, trf};
use crate::model::Project;
#[cfg(test)]
use crate::model::SamplerUse;
#[cfg(test)]
use crate::sampler_load::SamplerSource;
use crate::UiState;
use egui::{vec2, Ui};
#[cfg(test)]
use prowave_engine::drum_machine::key_of;
#[cfg(test)]
use prowave_engine::drum_machine::PadKind;
#[cfg(test)]
use prowave_engine::drum_machine::PADS;

/// The controls of Slice mode. `play` is the track whose keys play the slices. Returns whether
/// the user asked for the slices on drum pads (see [`to_pads`]).
pub(super) fn controls(
    ui: &mut Ui,
    p: &Project,
    s: &mut UiState,
    host: Host,
    play: usize,
    q: &mut QuickDef,
    wave: &Wave,
) -> bool {
    let view = host.view()(s);
    let mut slice = false;
    ui.horizontal(|ui| {
        ui.selectable_value(&mut view.by_beat, false, tr("Transient"));
        ui.selectable_value(&mut view.by_beat, true, tr("Beat"));
        if view.by_beat {
            for (beats, name) in [
                (4.0, "1/1"),
                (2.0, "1/2"),
                (1.0, "1/4"),
                (0.5, "1/8"),
                (0.25, "1/16"),
            ] {
                ui.selectable_value(&mut view.beats, beats, name);
            }
        } else {
            ui.label(tr("Sensitivity"));
            ui.add(egui::Slider::new(&mut view.sensitivity, 0.0..=1.0).show_value(false));
        }
        slice = ui.button(tr("Slice")).clicked();
    });
    if slice {
        let rate = wave.sample.sample_rate;
        let end = if q.end == 0 { wave.frames() } else { q.end };
        q.slices = if view.by_beat {
            let bpm = f64::from(p.tempo_at(p.position_beats));
            slice_at_beats(rate, q.start, end, bpm, view.beats)
        } else {
            slice_at_transients(&wave.sample.frames, rate, q.start, q.end, view.sensitivity)
        };
    }
    let count = q.slice_points().len();
    ui.horizontal(|ui| {
        ui.label(trf("Slices: {}", &[&count.to_string()]));
        if ui.button(tr("Clear Slices")).clicked() {
            q.slices.clear();
        }
        ui.label(tr("First Key"));
        ui.add(
            egui::DragValue::new(&mut q.slice_key)
                .range(0..=127)
                .custom_formatter(|v, _| key_name(v as u8)),
        );
    });
    ui.horizontal_wrapped(|ui| {
        for i in 0..count {
            let key = (usize::from(q.slice_key) + i).min(127) as u8;
            let button = ui.add(egui::Button::new(key_name(key)).min_size(vec2(36.0, 24.0)));
            if button.is_pointer_button_down_on() {
                hold_key(s, play, key, 100);
            }
        }
    });
    match host {
        Host::Track(_) => ui.button(tr("Copy Slices to Drum Pads")).clicked(),
        Host::Pad { .. } => ui
            .button(tr("Slice to Pads"))
            .on_hover_text(tr("The slices go onto this pad and the ones after it."))
            .clicked(),
    }
}

#[cfg(test)]
mod tests;
