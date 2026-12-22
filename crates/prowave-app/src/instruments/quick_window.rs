//! The Quick Sampler window (Logic: Quick Sampler): one sound dragged, loaded or recorded in,
//! trimmed on its waveform and played Classic, One Shot or cut into Slices.

use std::path::Path;

use egui::{vec2, Color32, Ui};

use super::common::{hold_key, pick_audio};
use super::mapping::note_in_name;
use super::quick::{slice_at_beats, slice_at_transients, QuickDef, QuickMode, MAX_SLICES};
use super::record::Recording;
use super::waveform::{self, Wave};
use crate::drum_machine_ui::key_name;
use crate::i18n::{tr, trf};
use crate::model::{Project, SamplerUse};
use crate::sampler_load::SamplerSource;
use crate::UiState;

const TRIM: Color32 = Color32::from_rgb(0x70, 0xd0, 0x80);
const LOOP: Color32 = Color32::from_rgb(0xe8, 0xc8, 0x50);
const SLICE: Color32 = Color32::from_rgb(0xff, 0x9f, 0x40);
/// How close, in points, the pointer has to be to take hold of a handle.
const REACH: f32 = 7.0;
pub(super) const WAVE_SIZE: egui::Vec2 = vec2(640.0, 150.0);

/// A handle on the waveform.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Handle {
    Start,
    End,
    LoopStart,
    LoopEnd,
    Slice(usize),
}

/// What the window remembers that is not part of the instrument.
pub struct View {
    recording: Option<Recording>,
    drag: Option<Handle>,
    by_beat: bool,
    sensitivity: f32,
    /// The slice length in quarter notes.
    beats: f64,
}

impl Default for View {
    fn default() -> Self {
        Self {
            recording: None,
            drag: None,
            by_beat: false,
            sensitivity: 0.7,
            beats: 1.0,
        }
    }
}

/// Makes track `ti`'s Sampler play the sound at `path` as a Quick Sampler, keeping the mode
/// and the dials. The trim, loop and slices start again.
pub fn load(p: &mut Project, s: &mut UiState, ti: usize, path: &Path) {
    let Some(t) = p.tracks.get(ti) else { return };
    let mut sampler = t
        .sampler
        .clone()
        .unwrap_or_else(|| SamplerUse::new(SamplerSource::Custom(String::new())));
    let mut q = match &sampler.source {
        SamplerSource::Quick(q) => (**q).clone(),
        _ => QuickDef::new(""),
    };
    q.path = path.to_path_buf();
    (q.start, q.end, q.loop_start, q.loop_end) = (0, 0, 0, 0);
    q.slices.clear();
    q.reverse = false;
    q.root = note_in_name(path).unwrap_or(60);
    sampler.source = SamplerSource::Quick(Box::new(q));
    sampler.edit = None;
    super::set_sampler(p, ti, sampler);
    s.instruments.waves.forget(path);
    s.instruments.error = None;
}

/// Ends the recording, if one is running, and loads it.
fn finish_recording(p: &mut Project, s: &mut UiState, ti: usize) {
    if let Some(recording) = s.instruments.quick_view.recording.take() {
        match recording.stop() {
            Ok(path) => load(p, s, ti, &path),
            Err(e) => s.instruments.error = Some(e),
        }
    }
}

pub fn show(ctx: &egui::Context, p: &mut Project, s: &mut UiState) {
    let Some(ti) = s.instruments.quick else {
        return;
    };
    let Some(current) = p.tracks.get(ti).and_then(|t| t.sampler.clone()) else {
        s.instruments.quick_view.recording = None;
        s.instruments.quick = None;
        return;
    };
    let mut next = current.clone();
    let mut open = true;
    let title = format!("{} · {}", tr("Quick Sampler"), p.tracks[ti].name);
    egui::Window::new(title)
        .id(egui::Id::unique("quick_sampler_window"))
        .open(&mut open)
        .resizable(false)
        .show(ctx, |ui| body(ui, p, s, ti, &mut next));
    if next != current {
        // A file loaded or recorded in this frame has already replaced the track's Sampler.
        if p.tracks[ti].sampler.as_ref() == Some(&current) {
            p.tracks[ti].sampler = Some(next);
        }
    }
    if !open {
        finish_recording(p, s, ti);
        s.instruments.quick = None;
    }
}

fn body(ui: &mut Ui, p: &mut Project, s: &mut UiState, ti: usize, next: &mut SamplerUse) {
    toolbar(ui, p, s, ti);
    if let Some(e) = &s.instruments.error {
        ui.colored_label(Color32::from_rgb(0xe0, 0x70, 0x60), e);
    }
    let SamplerSource::Quick(q) = &mut next.source else {
        ui.label(tr("Load an audio file to start."));
        return;
    };
    ui.horizontal(|ui| {
        for mode in QuickMode::ALL {
            ui.selectable_value(&mut q.mode, mode, tr(mode.name()));
        }
        ui.separator();
        ui.checkbox(&mut q.reverse, tr("Reverse"));
    });
    if q.path.as_os_str().is_empty() {
        ui.add_sized(
            WAVE_SIZE,
            egui::Label::new(tr("Drop an audio file here, load one or record.")),
        );
        return;
    }
    let wave = match s.instruments.waves.get(ui.ctx(), &q.path) {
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
    waveform_area(ui, s, ti, q, &wave);
    let name = q.path.file_name().map(|n| n.to_string_lossy().into_owned());
    ui.label(format!(
        "{} · {:.2} s",
        name.unwrap_or_default(),
        f64::from(wave.frames()) / f64::from(wave.sample.sample_rate)
    ));
    ui.horizontal(|ui| {
        if ui.button(tr("Trim Silence")).clicked() {
            trim_silence(q, &wave);
        }
        if ui.button(tr("Whole File")).clicked() {
            (q.start, q.end) = (0, 0);
        }
    });
    ui.separator();
    match q.mode {
        QuickMode::Classic => classic(ui, q, &wave),
        QuickMode::Slice => slicing(ui, p, s, ti, q, &wave),
        QuickMode::OneShot => root_key(ui, q),
    }
    ui.separator();
    sound(ui, &mut next.params, &mut next.settings);
}

fn toolbar(ui: &mut Ui, p: &mut Project, s: &mut UiState, ti: usize) {
    ui.horizontal(|ui| {
        if ui.button(tr("Load Sample…")).clicked() {
            if let Some(path) = pick_audio() {
                load(p, s, ti, &path);
            }
        }
        match &mut s.instruments.quick_view.recording {
            None => {
                if ui.button(format!("⏺ {}", tr("Record"))).clicked() {
                    match Recording::start(s.mixer.inputs.device.as_deref()) {
                        Ok(r) => {
                            s.instruments.quick_view.recording = Some(r);
                            s.instruments.error = None;
                        }
                        Err(e) => s.instruments.error = Some(e),
                    }
                }
            }
            Some(recording) => {
                let (seconds, level) = (recording.seconds(), recording.level());
                let stop = ui.button(format!("⏹ {}", tr("Stop"))).clicked();
                ui.add(
                    egui::ProgressBar::new(level.min(1.0))
                        .desired_width(120.0)
                        .text(format!("{seconds:.1} s")),
                );
                crate::redraw::next_frame(ui.ctx());
                if stop {
                    finish_recording(p, s, ti);
                }
            }
        }
    });
}

/// Which handle is within reach of `x`, the nearest one.
fn handle_at(q: &QuickDef, wave: &Wave, axis: &waveform::Axis, x: f32) -> Option<Handle> {
    handles(q, wave)
        .into_iter()
        .map(|(h, frame)| (h, (axis.x(frame) - x).abs()))
        .filter(|(_, d)| *d <= REACH)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(h, _)| h)
}

/// The handles shown and where they are.
fn handles(q: &QuickDef, wave: &Wave) -> Vec<(Handle, u32)> {
    let len = wave.frames();
    let end = if q.end == 0 { len } else { q.end.min(len) };
    let mut all = vec![(Handle::Start, q.start), (Handle::End, end)];
    if q.mode == QuickMode::Classic && q.looped {
        let loop_end = if q.loop_end == 0 { end } else { q.loop_end };
        all.push((Handle::LoopStart, q.loop_start.max(q.start)));
        all.push((Handle::LoopEnd, loop_end));
    }
    if q.mode == QuickMode::Slice {
        all.extend(
            q.slices
                .iter()
                .enumerate()
                .map(|(i, &f)| (Handle::Slice(i), f)),
        );
    }
    all
}

/// Moves a handle to `frame`, keeping the start before the end.
fn move_handle(q: &mut QuickDef, wave: &Wave, handle: Handle, frame: u32) {
    let len = wave.frames();
    let end = if q.end == 0 { len } else { q.end.min(len) };
    match handle {
        Handle::Start => q.start = frame.min(end.saturating_sub(16)),
        Handle::End => {
            let at = frame.max(q.start.saturating_add(16)).min(len);
            q.end = if at == len { 0 } else { at };
        }
        Handle::LoopStart => q.loop_start = frame.clamp(q.start, end.saturating_sub(16)),
        Handle::LoopEnd => q.loop_end = frame.clamp(q.loop_start.saturating_add(16).min(end), end),
        Handle::Slice(i) => {
            if let Some(slice) = q.slices.get_mut(i) {
                *slice = frame.clamp(q.start, end);
            }
        }
    }
}

/// The waveform with its handles. Dragging a handle moves it; in Slice mode a press on a slice
/// plays it, a double click cuts there and a right click on a cut removes it.
fn waveform_area(ui: &mut Ui, s: &mut UiState, ti: usize, q: &mut QuickDef, wave: &Wave) {
    let (response, axis) = waveform::draw(ui, wave, WAVE_SIZE, q.start, q.end);
    let pointer = response.interact_pointer_pos().or(response.hover_pos());
    let pressed = response.is_pointer_button_down_on() && ui.input(|i| i.pointer.primary_pressed());
    if let Some(pos) = pointer {
        if pressed {
            s.instruments.quick_view.drag = handle_at(q, wave, &axis, pos.x);
            if s.instruments.quick_view.drag.is_none() {
                audition(s, ti, q, axis.frame(pos.x));
            }
        }
        if response.dragged() {
            if let Some(h) = s.instruments.quick_view.drag {
                move_handle(q, wave, h, axis.frame(pos.x));
            }
        }
        if q.mode == QuickMode::Slice {
            if response.double_clicked() && q.slices.len() < MAX_SLICES - 1 {
                q.slices.push(axis.frame(pos.x));
                q.slices.sort_unstable();
                q.slices.dedup();
            }
            if response.secondary_clicked() {
                if let Some(Handle::Slice(i)) = handle_at(q, wave, &axis, pos.x) {
                    q.slices.remove(i);
                }
            }
        }
    }
    if !ui.input(|i| i.pointer.primary_down()) {
        // Slices are kept in order once the drag is over.
        if s.instruments.quick_view.drag.take().is_some() {
            q.slices.sort_unstable();
            q.slices.dedup();
        }
    }
    for (h, frame) in handles(q, wave) {
        let color = match h {
            Handle::Start | Handle::End => TRIM,
            Handle::LoopStart | Handle::LoopEnd => LOOP,
            Handle::Slice(_) => SLICE,
        };
        waveform::handle(ui, &axis, frame, color);
    }
}

/// Plays what was pressed: the slice at `frame`, or the sound on its root key.
fn audition(s: &mut UiState, ti: usize, q: &QuickDef, frame: u32) {
    let key = match q.mode {
        QuickMode::Slice => {
            let at = q.slice_points().iter().rposition(|&p| p <= frame);
            let Some(at) = at else { return };
            (usize::from(q.slice_key) + at).min(127) as u8
        }
        _ => q.root,
    };
    hold_key(s, ti, key, 100);
}

fn root_key(ui: &mut Ui, q: &mut QuickDef) {
    ui.horizontal(|ui| {
        ui.label(tr("Root Key"));
        ui.add(
            egui::DragValue::new(&mut q.root)
                .range(0..=127)
                .custom_formatter(|v, _| key_name(v as u8)),
        );
    });
}

fn classic(ui: &mut Ui, q: &mut QuickDef, wave: &Wave) {
    root_key(ui, q);
    if ui.checkbox(&mut q.looped, tr("Loop")).changed() && q.looped && q.loop_end == 0 {
        let end = if q.end == 0 { wave.frames() } else { q.end };
        // A new loop covers the second half of what plays.
        q.loop_start = q.start + end.saturating_sub(q.start) / 2;
    }
}

fn slicing(
    ui: &mut Ui,
    p: &mut Project,
    s: &mut UiState,
    ti: usize,
    q: &mut QuickDef,
    wave: &Wave,
) {
    let view = &mut s.instruments.quick_view;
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
                hold_key(s, ti, key, 100);
            }
        }
    });
    if ui.button(tr("Copy Slices to Drum Pads")).clicked() {
        to_pads(p, s, ti, q, wave);
    }
}

/// Gives a new track a Drum Machine whose first pads play the slices.
fn to_pads(p: &mut Project, s: &mut UiState, ti: usize, q: &QuickDef, wave: &Wave) {
    let len = wave.frames().max(1);
    let end = if q.end == 0 { len } else { q.end.min(len) };
    let points = q.slice_points();
    let mut kit = crate::drum_kit::DrumsUse::new();
    for (i, pad) in kit.pads.iter_mut().enumerate() {
        match points.get(i) {
            Some(&from) => {
                let to = points.get(i + 1).copied().unwrap_or(end);
                pad.settings = prowave_engine::drum_machine::PadKind::Sample.settings();
                pad.settings.start = from as f32 / len as f32;
                pad.settings.end = to as f32 / len as f32;
                pad.settings.reverse = q.reverse;
                pad.sample = Some(q.path.clone());
            }
            None => pad.settings = prowave_engine::drum_machine::PadKind::Empty.settings(),
        }
    }
    let name = p
        .tracks
        .get(ti)
        .map_or_else(String::new, |t| t.name.clone());
    let new = p.add_track(crate::model::TrackKind::Instrument);
    if let Some(t) = p.tracks.get_mut(new) {
        t.name = format!("{name} {}", tr("Slices"));
        t.drums = Some(kit);
    }
    s.show_drum_machine = Some(new);
}

/// Moves the trim to the first and last sound above -60 dB.
fn trim_silence(q: &mut QuickDef, wave: &Wave) {
    let loud = |f: &[f32; 2]| f[0].abs().max(f[1].abs()) > 0.001;
    let frames = &wave.sample.frames;
    let Some(first) = frames.iter().position(loud) else {
        return;
    };
    let last = frames
        .iter()
        .rposition(loud)
        .map_or(frames.len(), |l| l + 1);
    q.start = first.min(u32::MAX as usize) as u32;
    q.end = if last >= frames.len() { 0 } else { last as u32 };
}

/// The dials and the filter.
fn sound(
    ui: &mut Ui,
    params: &mut [f32; prowave_engine::sampler::PARAMS],
    settings: &mut prowave_engine::sampler::SamplerSettings,
) {
    super::synth_ui::dials(ui, params);
    super::synth_ui::filter(ui, &mut settings.filter);
}

#[cfg(test)]
mod tests {
    use super::*;
    use prowave_engine::sample_file::SampleData;
    use std::sync::Arc;

    /// Silence, a second of sound, silence.
    fn wave() -> Arc<Wave> {
        let mut frames = vec![[0.0f32; 2]; 30_000];
        for f in &mut frames[5_000..20_000] {
            *f = [0.5, -0.5];
        }
        Arc::new(Wave::new(Arc::new(SampleData::new(frames, 48_000))))
    }

    #[test]
    fn handles_move_within_their_bounds_and_trim_silence_finds_the_sound() {
        let wave = wave();
        let mut q = QuickDef::new("/a.wav");
        q.mode = QuickMode::Slice;
        q.slices = vec![8_000];
        move_handle(&mut q, &wave, Handle::End, 25_000);
        move_handle(&mut q, &wave, Handle::Start, 29_000);
        assert_eq!((q.start, q.end), (25_000 - 16, 25_000));
        move_handle(&mut q, &wave, Handle::Start, 1_000);
        move_handle(&mut q, &wave, Handle::End, u32::MAX);
        assert_eq!((q.start, q.end), (1_000, 0), "the end of the file is 0");
        move_handle(&mut q, &wave, Handle::Slice(0), 0);
        assert_eq!(q.slices, [1_000]);
        q.mode = QuickMode::Classic;
        q.looped = true;
        move_handle(&mut q, &wave, Handle::LoopStart, 12_000);
        move_handle(&mut q, &wave, Handle::LoopEnd, 2_000);
        assert_eq!((q.loop_start, q.loop_end), (12_000, 12_016));
        assert_eq!(handles(&q, &wave).len(), 4);
        trim_silence(&mut q, &wave);
        assert_eq!((q.start, q.end), (5_000, 20_000));
    }

    #[test]
    fn slices_go_onto_the_pads_of_a_new_drum_machine() {
        let wave = wave();
        let mut p = Project::empty();
        let mut s = UiState::new();
        let tracks = p.tracks.len();
        let mut q = QuickDef::new("/a.wav");
        q.mode = QuickMode::Slice;
        q.slices = vec![15_000];
        to_pads(&mut p, &mut s, 0, &q, &wave);
        assert_eq!(p.tracks.len(), tracks + 1);
        let new = s.show_drum_machine.expect("its window opens");
        let kit = p.tracks[new].drums.as_ref().expect("a drum machine");
        let st = |i: usize| (kit.pads[i].settings.start, kit.pads[i].settings.end);
        assert_eq!(st(0), (0.0, 0.5));
        assert_eq!(st(1), (0.5, 1.0));
        assert_eq!(kit.pads[1].sample.as_deref(), Some(Path::new("/a.wav")));
        assert_eq!(kit.pads[2].sample, None);
    }
}
