//! The Quick Sampler window of a Drum Machine pad (Logic: each pad of Drum Machine Designer is a
//! Quick Sampler): the pad's sound on its waveform, played Classic (while the key is held, with a
//! loop) or One Shot, forwards or backwards, with its tuning, level, envelope and filter. The
//! sound can be loaded, dropped or recorded, and cut into slices over this pad and the next ones.

use std::path::{Path, PathBuf};

use egui::{Color32, Ui};
use prowave_engine::drum_machine::{PadKind, PadSettings, PADS};
use prowave_engine::sampler::FilterMode;

use super::common::{pick_audio, slider};
use super::quick::{slice_at_beats, slice_at_transients, QuickDef, QuickMode};
use super::quick_window::{self, WAVE_SIZE};
use super::record::Recording;
use super::waveform::Wave;
use crate::drum_kit::{DrumsUse, PadUse};
use crate::i18n::{tr, trf};
use crate::model::Project;
use crate::UiState;

/// What the window remembers that is not part of the kit.
#[derive(Default)]
pub struct View {
    recording: Option<Recording>,
}

/// Opens the window of pad `pad` of the Drum Machine on track `ti`.
pub fn open(s: &mut UiState, ti: usize, pad: usize) {
    s.instruments.pad_quick = Some((ti, pad.min(PADS - 1)));
    s.instruments.pad_quick_view = View::default();
    s.instruments.error = None;
}

/// Puts the sound at `path` on the pad, which becomes a sample pad: the trim and the loop start
/// again, the channel strip stays.
pub fn load(p: &mut Project, s: &mut UiState, ti: usize, pad: usize, path: &Path) {
    let Some(pad) = p
        .tracks
        .get_mut(ti)
        .and_then(|t| t.drums.as_mut())
        .and_then(|k| k.pads.get_mut(pad))
    else {
        return;
    };
    match crate::drum_kit::check_sample(path) {
        Ok(()) => {
            put(pad, path.to_path_buf());
            s.instruments.waves.forget(path);
            s.instruments.error = None;
        }
        Err(e) => s.instruments.error = Some(e),
    }
}

/// Gives `pad` the sound at `path`, whole.
fn put(pad: &mut PadUse, path: PathBuf) {
    if pad.settings.kind != PadKind::Sample {
        pad.settings = keep_strip(PadKind::Sample.settings(), &pad.settings);
    }
    let st = &mut pad.settings;
    (st.start, st.end, st.loop_start, st.loop_end) = (0.0, 1.0, 0.0, 1.0);
    st.reverse = false;
    pad.sample = Some(path);
}

/// `sound` with the channel strip of `strip`.
fn keep_strip(sound: PadSettings, strip: &PadSettings) -> PadSettings {
    PadSettings {
        level_db: strip.level_db,
        pan: strip.pan,
        mute: strip.mute,
        solo: strip.solo,
        sends: strip.sends,
        ..sound
    }
}

/// Ends the recording, if one is running, and puts it on the pad.
fn finish_recording(p: &mut Project, s: &mut UiState, ti: usize, pad: usize) {
    if let Some(recording) = s.instruments.pad_quick_view.recording.take() {
        match recording.stop() {
            Ok(path) => load(p, s, ti, pad, &path),
            Err(e) => s.instruments.error = Some(e),
        }
    }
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
    let mut edited = kit.clone();
    let mut open = true;
    let title = format!(
        "{} · {} · {}",
        tr("Quick Sampler"),
        p.tracks[ti].name,
        trf("Pad {}: {}", &[&(pad + 1).to_string(), &kit.pad_label(pad)])
    );
    egui::Window::new(title)
        .id(egui::Id::unique("pad_quick_window"))
        .open(&mut open)
        .resizable(false)
        .show(ctx, |ui| body(ui, p, s, (ti, pad), &mut edited));
    // A file loaded or recorded in this frame has already changed the kit.
    if edited != kit && p.tracks[ti].drums.as_ref() == Some(&kit) {
        p.tracks[ti].drums = Some(edited);
    }
    if !open {
        finish_recording(p, s, ti, pad);
        s.instruments.pad_quick = None;
    }
}

fn body(
    ui: &mut Ui,
    p: &mut Project,
    s: &mut UiState,
    (ti, pad): (usize, usize),
    kit: &mut DrumsUse,
) {
    toolbar(ui, p, s, ti, pad);
    if let Some(e) = &s.instruments.error {
        ui.colored_label(Color32::from_rgb(0xe0, 0x70, 0x60), e);
    }
    let Some(path) = kit.pads[pad]
        .sample
        .clone()
        .filter(|_| kit.pads[pad].settings.kind == PadKind::Sample)
    else {
        ui.add_sized(
            WAVE_SIZE,
            egui::Label::new(tr("Drop an audio file here, load one or record.")),
        );
        return;
    };
    let st = &mut kit.pads[pad].settings;
    ui.horizontal(|ui| {
        ui.selectable_value(&mut st.gate, true, tr("Classic"));
        ui.selectable_value(&mut st.gate, false, tr("One Shot"));
        ui.separator();
        ui.checkbox(&mut st.reverse, tr("Reverse"));
        let looping = ui.add_enabled(st.gate, egui::Checkbox::new(&mut st.looped, tr("Loop")));
        if looping.changed() && st.looped && (st.loop_start, st.loop_end) == (0.0, 1.0) {
            // A new loop covers the second half of what plays.
            st.loop_start = st.start + (st.end - st.start) / 2.0;
        }
    });
    let wave = match s.instruments.waves.get(ui.ctx(), &path) {
        None => {
            ui.add_sized(WAVE_SIZE, egui::Spinner::new());
            return;
        }
        Some(Err(e)) => {
            ui.colored_label(
                Color32::from_rgb(0xe0, 0x70, 0x60),
                trf("Cannot load: {}", &[&e]),
            );
            return;
        }
        Some(Ok(wave)) => wave,
    };
    let len = wave.frames().max(1);
    let key = prowave_engine::drum_machine::key_of(pad);
    let before = as_quick(&path, st, len, key);
    let mut q = before.clone();
    quick_window::waveform_area(ui, s, ti, &mut q, &wave);
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned());
    ui.label(format!(
        "{} · {:.2} s",
        name.unwrap_or_default(),
        f64::from(wave.frames()) / f64::from(wave.sample.sample_rate)
    ));
    ui.horizontal(|ui| {
        if ui.button(tr("Trim Silence")).clicked() {
            quick_window::trim_silence(&mut q, &wave);
        }
        if ui.button(tr("Whole File")).clicked() {
            (q.start, q.end) = (0, 0);
        }
    });
    apply(&before, &q, st, len);
    ui.separator();
    sound(ui, st);
    ui.separator();
    slicing(ui, p, s, pad, &q, &wave, kit);
}

fn toolbar(ui: &mut Ui, p: &mut Project, s: &mut UiState, ti: usize, pad: usize) {
    ui.horizontal(|ui| {
        if ui.button(tr("Load Sample…")).clicked() {
            if let Some(path) = pick_audio() {
                load(p, s, ti, pad, &path);
            }
        }
        match &mut s.instruments.pad_quick_view.recording {
            None => {
                if quick_window::record_button(ui) {
                    s.instruments.pad_quick_view.recording = quick_window::begin_recording(s);
                }
            }
            Some(recording) => {
                if quick_window::recording_meter(ui, recording) {
                    finish_recording(p, s, ti, pad);
                }
            }
        }
    });
}

/// The pad's part of the file as the waveform's handles see it (positions in frames; an end of
/// 0 is the end of the file).
fn as_quick(path: &Path, st: &PadSettings, len: u32, key: u8) -> QuickDef {
    let frame = |f: f32| (f64::from(f.clamp(0.0, 1.0)) * f64::from(len)).round() as u32;
    let end = |f: f32| if f >= 1.0 { 0 } else { frame(f) };
    QuickDef {
        mode: if st.gate {
            QuickMode::Classic
        } else {
            QuickMode::OneShot
        },
        start: frame(st.start),
        end: end(st.end),
        root: key,
        looped: st.looped,
        loop_start: frame(st.loop_start),
        loop_end: end(st.loop_end),
        reverse: st.reverse,
        slice_key: 0,
        ..QuickDef::new(path)
    }
}

/// Writes the handles that were moved back into the pad's fractions.
fn apply(before: &QuickDef, after: &QuickDef, st: &mut PadSettings, len: u32) {
    let part = |frame: u32| (f64::from(frame) / f64::from(len.max(1))).min(1.0) as f32;
    let end = |frame: u32| if frame == 0 { 1.0 } else { part(frame) };
    if after.start != before.start {
        st.start = part(after.start);
    }
    if after.end != before.end {
        st.end = end(after.end);
    }
    if after.loop_start != before.loop_start {
        st.loop_start = part(after.loop_start);
    }
    if after.loop_end != before.loop_end {
        st.loop_end = end(after.loop_end);
    }
}

/// Tuning, level, envelope and filter.
fn sound(ui: &mut Ui, st: &mut PadSettings) {
    egui::Grid::new("pad_quick_sound")
        .num_columns(2)
        .spacing([10.0, 4.0])
        .show(ui, |ui| {
            slider(ui, tr("Tune"), &mut st.tune, -12.0..=12.0, " st", false);
            slider(ui, tr("Level"), &mut st.level_db, -24.0..=6.0, " dB", false);
            slider(
                ui,
                tr("Attack"),
                &mut st.attack_ms,
                0.0..=2000.0,
                " ms",
                false,
            );
            slider(
                ui,
                tr("Release"),
                &mut st.release_ms,
                1.0..=5000.0,
                " ms",
                false,
            );
            ui.label(tr("Filter"));
            egui::ComboBox::from_id_salt("pad_quick_filter")
                .selected_text(st.filter.map_or(tr("Off"), |f| tr(f.name())))
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut st.filter, None, tr("Off"));
                    for &mode in FilterMode::ALL {
                        ui.selectable_value(&mut st.filter, Some(mode), tr(mode.name()));
                    }
                });
            ui.end_row();
            if st.filter.is_some() {
                slider(
                    ui,
                    tr("Cutoff"),
                    &mut st.cutoff_hz,
                    20.0..=20_000.0,
                    " Hz",
                    true,
                );
                slider(ui, tr("Resonance"), &mut st.resonance, 0.0..=1.0, "", false);
            }
        });
}

fn slicing(
    ui: &mut Ui,
    p: &mut Project,
    s: &mut UiState,
    pad: usize,
    q: &QuickDef,
    wave: &Wave,
    kit: &mut DrumsUse,
) {
    let view = &mut s.instruments.quick_view;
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
    });
    let button = ui
        .button(tr("Slice to Pads"))
        .on_hover_text(tr("The slices go onto this pad and the ones after it."));
    if button.clicked() {
        let rate = wave.sample.sample_rate;
        let end = if q.end == 0 { wave.frames() } else { q.end };
        let mut sliced = q.clone();
        sliced.slices = if view.by_beat {
            let bpm = f64::from(p.tempo_at(p.position_beats));
            slice_at_beats(rate, q.start, end, bpm, view.beats)
        } else {
            slice_at_transients(&wave.sample.frames, rate, q.start, q.end, view.sensitivity)
        };
        slice_to_pads(kit, pad, &sliced.slice_points(), end, wave.frames());
    }
}

/// Lays the slices that start at `points` (the last ends at `end`, in a file of `len` frames)
/// onto pad `pad` and the ones after it, each a One Shot with the pad's sound and its own strip.
fn slice_to_pads(kit: &mut DrumsUse, pad: usize, points: &[u32], end: u32, len: u32) {
    let Some(source) = kit.pads.get(pad).cloned() else {
        return;
    };
    let len = f64::from(len.max(1));
    for (i, (target, &from)) in kit.pads.iter_mut().skip(pad).zip(points).enumerate() {
        let to = points.get(i + 1).copied().unwrap_or(end);
        let mut settings = keep_strip(source.settings, &target.settings);
        settings.start = (f64::from(from) / len) as f32;
        settings.end = (f64::from(to) / len).min(1.0) as f32;
        (settings.gate, settings.looped) = (false, false);
        (settings.loop_start, settings.loop_end) = (0.0, 1.0);
        target.settings = settings;
        target.sample.clone_from(&source.sample);
    }
}

#[cfg(test)]
mod tests;
