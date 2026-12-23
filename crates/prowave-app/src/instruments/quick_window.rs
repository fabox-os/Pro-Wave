//! The Quick Sampler window (Logic: Quick Sampler): one sound dragged, loaded or recorded in,
//! trimmed on its waveform and played Classic, One Shot or cut into Slices. The window of a Drum
//! Machine pad (`pad_quick.rs`) is the same one on the pad's Quick Sampler.

use crate::egui_edge::ContextWaker;
use std::path::Path;

use egui::{Color32, Ui};

use super::common::pick_audio;
use super::mapping::note_in_name;
use super::quick::{QuickDef, QuickMode};
use super::record::Recording;
use super::waveform::Wave;
use super::{quick_slicing, quick_wave};
use crate::drum_machine_ui::key_name;
use crate::i18n::{tr, trf};
use crate::model::{Project, SamplerUse};
use crate::sampler_load::SamplerSource;
use crate::UiState;

pub(super) const WAVE_SIZE: egui::Vec2 = egui::vec2(640.0, 150.0);

/// What a window remembers that is not part of the instrument.
pub struct View {
    pub(super) recording: Option<Recording>,
    pub(super) drag: Option<quick_wave::Handle>,
    pub(super) by_beat: bool,
    pub(super) sensitivity: f32,
    /// The slice length in quarter notes.
    pub(super) beats: f64,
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

/// Whose Quick Sampler a window shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Host {
    /// A track's instrument.
    Track(usize),
    /// Pad `pad` of the Drum Machine on track `track`.
    Pad { track: usize, pad: usize },
}

impl Host {
    pub(super) fn view(self) -> fn(&mut UiState) -> &mut View {
        match self {
            Host::Track(_) => |s| &mut s.instruments.quick_view,
            Host::Pad { .. } => |s| &mut s.instruments.pad_quick_view,
        }
    }

    /// The track whose keys play what the window shows: a pad's own track.
    fn played_on(self, p: &Project) -> usize {
        match self {
            Host::Track(track) => track,
            Host::Pad { track, pad } => p.pad_track(track, pad).unwrap_or(track),
        }
    }

    fn load(self, p: &mut Project, s: &mut UiState, path: &Path) {
        match self {
            Host::Track(track) => load(p, s, track, path),
            Host::Pad { track, pad } => super::pad_quick::load(p, s, track, pad, path),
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
pub(super) fn finish_recording(p: &mut Project, s: &mut UiState, host: Host) {
    if let Some(recording) = host.view()(s).recording.take() {
        match recording.stop() {
            Ok(path) => host.load(p, s, &path),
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
    let host = Host::Track(ti);
    egui::Window::new(title)
        .id(egui::Id::unique("quick_sampler_window"))
        .open(&mut open)
        .resizable(false)
        .show(ctx, |ui| scrolled(ui, |ui| body(ui, p, s, host, &mut next)));
    if next != current {
        // A file loaded or recorded in this frame has already replaced the track's Sampler.
        if p.tracks[ti].sampler.as_ref() == Some(&current) {
            p.tracks[ti].sampler = Some(next);
        }
    }
    if !open {
        finish_recording(p, s, host);
        s.instruments.quick = None;
    }
}

/// A window taller than the screen scrolls.
pub(super) fn scrolled(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    let room = (ui.ctx().content_rect().height() - 90.0).max(200.0);
    egui::ScrollArea::vertical()
        .max_height(room)
        .min_scrolled_height(room)
        .show(ui, add);
}

pub(super) fn body(
    ui: &mut Ui,
    p: &mut Project,
    s: &mut UiState,
    host: Host,
    next: &mut SamplerUse,
) {
    toolbar(ui, p, s, host);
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
    let wave = match s.instruments.waves.get(&ui.ctx().waker(), &q.path) {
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
    let play = host.played_on(p);
    quick_wave::waveform_area(ui, s, host.view(), play, q, &wave);
    let name = q.path.file_name().map(|n| n.to_string_lossy().into_owned());
    ui.label(format!(
        "{} · {:.2} s",
        name.unwrap_or_default(),
        f64::from(wave.frames()) / f64::from(wave.sample.sample_rate)
    ));
    ui.horizontal(|ui| {
        if ui.button(tr("Trim Silence")).clicked() {
            quick_wave::trim_silence(q, &wave);
        }
        if ui.button(tr("Whole File")).clicked() {
            (q.start, q.end) = (0, 0);
        }
    });
    ui.separator();
    let mut copy = false;
    match q.mode {
        QuickMode::Classic => classic(ui, q, &wave),
        QuickMode::Slice => copy = quick_slicing::controls(ui, p, s, host, play, q, &wave),
        QuickMode::OneShot => root_key(ui, q),
    }
    ui.separator();
    sound(ui, &mut next.params, &mut next.settings);
    if copy {
        quick_slicing::to_pads(p, s, host, next, wave.frames());
    }
}

fn toolbar(ui: &mut Ui, p: &mut Project, s: &mut UiState, host: Host) {
    ui.horizontal(|ui| {
        if ui.button(tr("Load Sample…")).clicked() {
            if let Some(path) = pick_audio() {
                host.load(p, s, &path);
            }
        }
        match &mut host.view()(s).recording {
            None => {
                if record_button(ui) {
                    let recording = begin_recording(s);
                    host.view()(s).recording = recording;
                }
            }
            Some(recording) => {
                if recording_meter(ui, recording) {
                    finish_recording(p, s, host);
                }
            }
        }
    });
}

/// The Record button; whether it was pressed.
pub(super) fn record_button(ui: &mut Ui) -> bool {
    ui.button(format!("⏺ {}", tr("Record"))).clicked()
}

/// Starts recording the input chosen for the program; says why when it cannot.
pub(super) fn begin_recording(s: &mut UiState) -> Option<Recording> {
    let device = s.mixer.inputs.effective();
    match Recording::start(device, s.instruments.open_input.as_deref_mut()) {
        Ok(recording) => {
            s.instruments.error = None;
            Some(recording)
        }
        Err(e) => {
            s.instruments.error = Some(e);
            None
        }
    }
}

/// The Stop button and the level of a running recording; whether Stop was pressed.
pub(super) fn recording_meter(ui: &mut Ui, recording: &mut Recording) -> bool {
    let (seconds, level) = (recording.seconds(), recording.level());
    let stop = ui.button(format!("⏹ {}", tr("Stop"))).clicked();
    ui.add(
        egui::ProgressBar::new(level.min(1.0))
            .desired_width(120.0)
            .text(format!("{seconds:.1} s")),
    );
    crate::redraw::next_frame(ui.ctx());
    stop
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

/// The dials, the filter and, folded away, the envelopes, LFOs and modulation matrix.
fn sound(
    ui: &mut Ui,
    params: &mut [f32; prowave_engine::sampler::PARAMS],
    settings: &mut prowave_engine::sampler::SamplerSettings,
) {
    super::synth_ui::dials(ui, params);
    super::synth_ui::filter(ui, &mut settings.filter);
    ui.collapsing(tr("Modulation"), |ui| {
        super::synth_ui::generators(ui, settings);
        ui.separator();
        super::synth_ui::matrix(ui, settings);
    });
}
