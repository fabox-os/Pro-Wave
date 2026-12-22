//! The Quick Sampler's Slice mode: cutting the sound at transients or beats, playing the slices
//! and spreading them over Drum Machine pads.

use egui::{vec2, Ui};
use prowave_engine::drum_machine::{key_of, PadKind, PADS};

use super::common::hold_key;
use super::quick::{slice_at_beats, slice_at_transients, QuickDef, QuickMode};
use super::quick_window::Host;
use super::waveform::Wave;
use crate::drum_kit::DrumsUse;
use crate::drum_machine_ui::key_name;
use crate::i18n::{tr, trf};
use crate::model::{Project, SamplerUse, TrackKind};
use crate::sampler_load::SamplerSource;
use crate::UiState;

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

/// Puts the slices of `sampler`, whose file has `len` frames, on drum pads: from a pad's window
/// onto that pad and the ones after it, else onto the first pads of a new Drum Machine track.
pub(super) fn to_pads(
    p: &mut Project,
    s: &mut UiState,
    host: Host,
    sampler: &SamplerUse,
    len: u32,
) {
    match host {
        Host::Pad { track, pad } => {
            let Some(mut kit) = p.tracks.get(track).and_then(|t| t.drums.clone()) else {
                return;
            };
            spread(&mut kit, pad, sampler, len);
            p.set_drums(track, kit);
        }
        Host::Track(ti) => {
            let mut kit = DrumsUse::new();
            for pad in &mut kit.pads {
                pad.settings = PadKind::Empty.settings();
            }
            spread(&mut kit, 0, sampler, len);
            let name = p
                .tracks
                .get(ti)
                .map_or_else(String::new, |t| t.name.clone());
            let new = p.add_track(TrackKind::Instrument);
            if let Some(t) = p.tracks.get_mut(new) {
                t.name = format!("{name} {}", tr("Slices"));
                t.drums = Some(kit);
            }
            s.show_drum_machine = Some(new);
        }
    }
}

/// Gives pad `first` and the ones after it a One Shot of one slice of `sampler` each, with the
/// sampler's dials, filter and modulation. What does not fit on the pads is left.
fn spread(kit: &mut DrumsUse, first: usize, sampler: &SamplerUse, len: u32) {
    let SamplerSource::Quick(q) = &sampler.source else {
        return;
    };
    let end = if q.end == 0 { len } else { q.end.min(len) };
    let points = q.slice_points();
    for (i, (pad, &from)) in kit.pads.iter_mut().skip(first).zip(&points).enumerate() {
        let to = points.get(i + 1).copied().unwrap_or(end);
        let index = (first + i).min(PADS - 1);
        let mut slice = (**q).clone();
        slice.mode = QuickMode::OneShot;
        (slice.start, slice.end) = (from, if to >= len { 0 } else { to });
        (slice.looped, slice.loop_start, slice.loop_end) = (false, 0, 0);
        slice.slices.clear();
        (slice.root, slice.slice_key) = (key_of(index), key_of(index));
        if pad.settings.kind != PadKind::Sample {
            pad.settings = PadKind::Sample.settings();
        }
        let mut own = sampler.clone();
        own.source = SamplerSource::Quick(Box::new(slice));
        own.edit = None;
        pad.sampler = Some(Box::new(own));
    }
}

#[cfg(test)]
mod tests;
