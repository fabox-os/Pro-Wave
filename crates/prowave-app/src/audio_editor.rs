//! The Audio Track Editor (View > Show Audio Editor; Window > Audio Editor), as Logic's: the
//! selected audio region's waveform with its trim edges and region gain, its transient markers,
//! and Flex Time (mode, its settings, Flex markers, quantize) and Flex Pitch (the notes on a
//! pitch grid, scale quantize and the settings of a note).
use crate::editor_pane::{self, Pane};
use crate::flex_edit::{self, Command};
use crate::i18n::tr;
use crate::menu_features::{Feature, WindowId};
use crate::model::{AudioRegion, Project, MAX_REGION_GAIN, MIN_REGION_GAIN};
use crate::scales::{self, Scale};
use crate::waker::Waker;
use crate::UiState;
use egui::Ui;
use prowave_engine::FlexMode;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver};

const LABELS: &[&str] = &["Show Audio Editor", "Audio Editor"];

pub(crate) const FEATURE: Feature = Feature {
    labels: LABELS,
    checkable: &["Show Audio Editor"],
    enabled: |label, p, s| label != "Audio Editor" || target(p, s).is_some(),
    checked: |_, _, s| editor_pane::docked(s, Pane::AudioEditor),
    apply: |label, _, s| {
        if label == "Audio Editor" {
            editor_pane::open_window(s, Pane::AudioEditor);
        } else {
            editor_pane::toggle(s, Pane::AudioEditor);
        }
    },
    window: Some(WindowId::AudioEditor),
    ..Feature::NONE
};

/// The entries' window and per-frame work.
pub(crate) fn frame(ctx: &egui::Context, p: &mut Project, s: &mut UiState) {
    editor_pane::window(ctx, p, s, Pane::AudioEditor);
    // A drag that ended without the editor seeing it (it was closed) is over too.
    if !ctx.input(|i| i.pointer.any_down()) {
        s.flex.editor_dragging = false;
        s.audio_editor.drag = None;
    }
}

pub(crate) mod file_ops;

/// What the editor shows.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub enum View {
    #[default]
    Track,
    FlexTime,
    FlexPitch,
}

/// The loudness curve of a recording, from which its transients are found.
struct Strength {
    path: PathBuf,
    job: Option<Receiver<Result<Vec<f32>, String>>>,
    found: Vec<f32>,
}

pub struct AudioEditorState {
    pub view: View,
    /// Points per second of audio; 0 fits the whole recording.
    pub zoom: f32,
    pub drag: Option<crate::audio_editor_wave::Drag>,
    /// Clicking and dragging edit transient markers, not Flex markers.
    pub edit_transients: bool,
    pub selected_note: Option<usize>,
    pub root: u8,
    pub scale: Scale,
    /// How far Scale Quantize moves a note, in percent.
    pub amount: u8,
    /// The stretch selected in a recording: its file and two seconds of it.
    pub(crate) selection: Option<(PathBuf, f64, f64)>,
    /// Moving the anchor leaves the region where it is in the song.
    pub(crate) lock_position: bool,
    /// Where a selection being dragged started.
    pub(crate) select_from: f64,
    /// The project key `root` and `scale` were last taken from.
    key: Option<&'static str>,
    strength: Option<Strength>,
}

impl Default for AudioEditorState {
    fn default() -> Self {
        Self {
            view: View::Track,
            zoom: 0.0,
            drag: None,
            edit_transients: false,
            selected_note: None,
            root: 0,
            scale: Scale::Major,
            amount: 100,
            selection: None,
            lock_position: false,
            select_from: 0.0,
            key: None,
            strength: None,
        }
    }
}

impl AudioEditorState {
    /// The seconds selected in the recording of `a`.
    pub(crate) fn selection_of(&self, a: &AudioRegion) -> Option<(f64, f64)> {
        let (path, from, to) = self.selection.as_ref()?;
        (*path == a.file.path).then_some((*from, *to))
    }

    /// The loudness curve of the recording at `path`, read in the background.
    pub(crate) fn strength(&mut self, waker: &Waker, file: &Path) -> Option<&[f32]> {
        if self.strength.as_ref().is_none_or(|s| s.path != file) {
            let (tx, rx) = channel();
            let path = file.to_path_buf();
            let spawned = crate::host::Builder::new()
                .name("prowave-transients".into())
                .spawn(move || {
                    let found = prowave_engine::AudioFile::open(&path)
                        .and_then(|f| f.analyze())
                        .map(|a| a.strength)
                        .map_err(|e| e.to_string());
                    let _ = tx.send(found);
                });
            self.strength = Some(Strength {
                path: file.to_path_buf(),
                job: spawned.is_ok().then_some(rx),
                found: Vec::new(),
            });
        }
        let strength = self.strength.as_mut()?;
        if let Some(job) = &strength.job {
            match job.try_recv() {
                Ok(found) => {
                    strength.found = found.unwrap_or_default();
                    strength.job = None;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    waker.wake_after(std::time::Duration::from_millis(100));
                    return None;
                }
                Err(_) => strength.job = None,
            }
        }
        Some(&strength.found)
    }
}

/// The audio region the editor works on.
pub(crate) fn target(p: &Project, s: &UiState) -> Option<(usize, usize)> {
    editor_pane::region_for(p, s, |r| r.audio.is_some())
}

pub(crate) fn draw(ui: &mut Ui, p: &mut Project, s: &mut UiState) {
    let Some((t, r)) = target(p, s) else {
        editor_pane::empty(ui, tr("Select an audio region to edit it."), None);
        return;
    };
    if s.audio_editor.key != Some(p.key) {
        s.audio_editor.key = Some(p.key);
        (s.audio_editor.root, s.audio_editor.scale) = scales::of_key(p.key);
    }
    egui::Frame::new().inner_margin(6).show(ui, |ui| {
        toolbar(ui, p, s, t, r);
        match s.audio_editor.view {
            View::Track => {
                track_controls(ui, p, s, t, r);
                crate::audio_editor_wave::canvas(ui, p, s, t, r);
            }
            View::FlexTime => {
                time_controls(ui, p, s, t, r);
                crate::audio_editor_wave::canvas(ui, p, s, t, r);
            }
            View::FlexPitch => crate::audio_editor_pitch::show(ui, p, s, t, r),
        }
    });
}

fn mode_of(p: &Project, t: usize, r: usize) -> Option<FlexMode> {
    Some(flex_edit::audio_of(p, t, r)?.flex.as_ref()?.mode)
}

/// Shows `view`, turning Flex on for the region when the view needs it (which changes no
/// sound until something is moved).
pub(crate) fn set_view(p: &mut Project, s: &mut UiState, (t, r): (usize, usize), view: View) {
    s.audio_editor.view = view;
    s.audio_editor.selected_note = None;
    let fallback = match view {
        View::Track => return,
        View::FlexTime => FlexMode::Rhythmic,
        View::FlexPitch => FlexMode::Monophonic,
    };
    if mode_of(p, t, r).is_none() {
        flex_edit::set_mode(p, t, r, fallback);
    }
}

fn toolbar(ui: &mut Ui, p: &mut Project, s: &mut UiState, t: usize, r: usize) {
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(&p.tracks[t].regions[r].name).strong());
        ui.separator();
        for (view, label) in [
            (View::Track, tr("Track")),
            (View::FlexTime, tr("Flex Time")),
            (View::FlexPitch, tr("Flex Pitch")),
        ] {
            if ui
                .selectable_label(s.audio_editor.view == view, label)
                .clicked()
            {
                set_view(p, s, (t, r), view);
            }
        }
        if mode_of(p, t, r).is_some() && ui.button(tr("Remove Flex Edits")).clicked() {
            s.flex.remove_later(t, r);
            s.audio_editor.view = View::Track;
        }
        ui.separator();
        ui.label(tr("Zoom"));
        ui.add(
            egui::Slider::new(&mut s.audio_editor.zoom, 0.0..=2000.0)
                .logarithmic(true)
                .show_value(false),
        );
    });
}

/// The transient marker tools, in the Track and Flex Time views.
fn transient_controls(ui: &mut Ui, p: &mut Project, s: &mut UiState, t: usize, r: usize) {
    if ui
        .selectable_label(s.audio_editor.edit_transients, tr("Edit Transients"))
        .clicked()
    {
        s.audio_editor.edit_transients = !s.audio_editor.edit_transients;
    }
    let now = flex_edit::audio_of(p, t, r)
        .and_then(|a| a.flex.as_ref())
        .map_or(0.5, |f| f.sensitivity);
    for (label, step) in [("−", -0.1f32), ("+", 0.1)] {
        if ui.small_button(label).clicked() {
            set_sensitivity(p, (t, r), now + step);
        }
    }
    ui.label(tr("Transients"));
}

/// More or fewer transients; hand edits of them are dropped.
pub(crate) fn set_sensitivity(p: &mut Project, (t, r): (usize, usize), sensitivity: f32) {
    let mode = mode_of(p, t, r).unwrap_or_default();
    flex_edit::set_mode(p, t, r, mode);
    if let Some(f) = p.tracks[t].regions[r]
        .audio
        .as_mut()
        .and_then(|a| a.flex.as_mut())
    {
        f.sensitivity = sensitivity.clamp(0.0, 1.0);
        f.transients = None;
        p.song_rev += 1;
    }
}

fn track_controls(ui: &mut Ui, p: &mut Project, s: &mut UiState, t: usize, r: usize) {
    ui.horizontal(|ui| {
        ui.label(tr("Gain:"));
        let params = &mut p.tracks[t].regions[r].params;
        let mut gain = params.gain_db;
        let resp = ui.add(
            egui::DragValue::new(&mut gain)
                .range(MIN_REGION_GAIN..=MAX_REGION_GAIN)
                .speed(0.1)
                .suffix(" dB"),
        );
        let mut reverse = params.reverse;
        let turned = ui.checkbox(&mut reverse, tr("Reverse")).changed();
        if resp.changed() || turned {
            params.gain_db = gain;
            params.reverse = reverse;
            p.song_rev += 1;
        }
        ui.separator();
        let trimmed = flex_edit::audio_of(p, t, r).is_some_and(|a| a.plays_part());
        if ui
            .add_enabled(trimmed, egui::Button::new(tr("Reset Trim")))
            .clicked()
        {
            crate::audio_editor_wave::trim(p, (t, r), 0.0, f64::MAX);
        }
        ui.separator();
        transient_controls(ui, p, s, t, r);
    });
}

fn time_controls(ui: &mut Ui, p: &mut Project, s: &mut UiState, t: usize, r: usize) {
    let Some(mode) = mode_of(p, t, r) else {
        // Removed since the view was chosen.
        s.audio_editor.view = View::Track;
        return;
    };
    ui.horizontal_wrapped(|ui| {
        egui::ComboBox::from_id_salt("audio_editor_mode")
            .selected_text(flex_edit::mode_label(mode))
            .show_ui(ui, |ui| {
                for m in FlexMode::ALL {
                    if ui
                        .selectable_label(m == mode, flex_edit::mode_label(m))
                        .clicked()
                    {
                        flex_edit::set_mode(p, t, r, m);
                    }
                }
            });
        mode_settings(ui, p, s, t, r);
        ui.separator();
        quantize_menu(ui, p, s, t, r);
        if ui.button(tr("Make Groove Template")).clicked() {
            flex_edit::start(p, s, t, r, Command::MakeGroove);
        }
        if ui.button(tr("Reset Markers")).clicked() {
            if let Some(f) = p.tracks[t].regions[r]
                .audio
                .as_mut()
                .and_then(|a| a.flex.as_mut())
            {
                f.markers.clear();
                p.song_rev += 1;
            }
        }
        ui.separator();
        transient_controls(ui, p, s, t, r);
    });
}

/// The settings of the region's Flex mode (Logic: the Flex parameters of the Track inspector).
fn mode_settings(ui: &mut Ui, p: &mut Project, s: &mut UiState, t: usize, r: usize) {
    let Some(f) = p.tracks[t].regions[r]
        .audio
        .as_mut()
        .and_then(|a| a.flex.as_mut())
    else {
        return;
    };
    let mut params = f.params;
    let mut dragging = false;
    let mut slider = |ui: &mut Ui, label: &str, v: &mut f32, lo: f32, hi: f32, unit: &str| {
        ui.label(label);
        let resp = ui.add(
            egui::DragValue::new(v)
                .range(lo..=hi)
                .speed((hi - lo) / 200.0)
                .suffix(unit),
        );
        dragging |= resp.dragged();
    };
    let percent = |x: f32| x * 100.0;
    match f.mode {
        FlexMode::Slicing => {
            ui.checkbox(&mut params.fill_gaps, tr("Fill Gaps"));
            let mut decay = percent(params.decay);
            slider(ui, tr("Decay"), &mut decay, 0.0, 100.0, " %");
            params.decay = decay / 100.0;
            let mut length = percent(params.slice_length);
            slider(ui, tr("Slice Length"), &mut length, 10.0, 100.0, " %");
            params.slice_length = length / 100.0;
        }
        FlexMode::Rhythmic => {
            let mut length = params.loop_length * 1000.0;
            slider(ui, tr("Loop Length"), &mut length, 10.0, 500.0, " ms");
            params.loop_length = length / 1000.0;
            let mut offset = params.loop_offset * 1000.0;
            slider(ui, tr("Loop Offset"), &mut offset, 0.0, 200.0, " ms");
            params.loop_offset = offset / 1000.0;
            let mut decay = percent(params.decay);
            slider(ui, tr("Decay"), &mut decay, 0.0, 100.0, " %");
            params.decay = decay / 100.0;
        }
        FlexMode::Monophonic => {
            ui.checkbox(&mut params.percussive, tr("Percussive"));
        }
        FlexMode::Tempophone => {
            let mut grain = params.grain * 1000.0;
            slider(ui, tr("Grain Size"), &mut grain, 5.0, 250.0, " ms");
            params.grain = grain / 1000.0;
            let mut fade = percent(params.grain_crossfade);
            slider(ui, tr("Crossfade"), &mut fade, 0.0, 100.0, " %");
            params.grain_crossfade = fade / 100.0;
        }
        FlexMode::Polyphonic | FlexMode::Speed => {}
    }
    if params.clamped() != f.params {
        f.params = params.clamped();
        p.song_rev += 1;
    }
    s.flex.editor_dragging |= dragging;
}

fn quantize_menu(ui: &mut Ui, p: &Project, s: &mut UiState, t: usize, r: usize) {
    ui.menu_button(tr("Quantize"), |ui| {
        let mut chosen = None;
        for (label, grid) in [("1/4", 1.0), ("1/8", 0.5), ("1/16", 0.25), ("1/32", 0.125)] {
            if ui.button(label).clicked() {
                chosen = Some(Command::Quantize { grid });
            }
        }
        ui.separator();
        let has_groove = crate::groove::groove_track(p).is_some();
        if ui
            .add_enabled(has_groove, egui::Button::new(tr("Groove Track")))
            .clicked()
        {
            chosen = Some(Command::QuantizeGroove(None));
        }
        for (i, g) in p.groove_templates.iter().enumerate() {
            if ui.button(&g.name).clicked() {
                chosen = Some(Command::QuantizeGroove(Some(i)));
            }
        }
        if let Some(command) = chosen {
            flex_edit::start(p, s, t, r, command);
            ui.close();
        }
    });
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
#[path = "audio_editor_tests.rs"]
mod tests;
