//! The Audio Track Editor (View > Show Audio Editor; Window > Audio Editor), as Logic's: the
//! selected audio region's waveform with its trim edges and region gain, its transient markers,
//! and Flex Time (mode, its settings, Flex markers, quantize) and Flex Pitch (the notes on a
//! pitch grid, scale quantize and the settings of a note).
use crate::editor_pane;
use crate::editor_pane::Pane;
use crate::flex_edit;
use crate::menu_features::Feature;
use crate::menu_features::WindowId;
use crate::model::AudioRegion;
pub use crate::model::Project;
use crate::model::{MAX_REGION_GAIN, MIN_REGION_GAIN};
use crate::scales::Scale;
use crate::waker::Waker;
use crate::ViewState;
use prowave_engine::FlexMode;
use std::path::Path;
use std::path::PathBuf;
use std::sync::mpsc::channel;
use std::sync::mpsc::Receiver;

const LABELS: &[&str] = &["Show Audio Editor", "Audio Editor"];

pub const FEATURE: Feature = Feature {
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

pub mod file_ops;
pub mod flex_settings;
pub mod pitch;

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
    pub selection: Option<(PathBuf, f64, f64)>,
    /// Moving the anchor leaves the region where it is in the song.
    pub lock_position: bool,
    /// Where a selection being dragged started.
    pub select_from: f64,
    /// The project key `root` and `scale` were last taken from.
    pub key: Option<&'static str>,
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
    pub fn selection_of(&self, a: &AudioRegion) -> Option<(f64, f64)> {
        let (path, from, to) = self.selection.as_ref()?;
        (*path == a.file.path).then_some((*from, *to))
    }

    /// The loudness curve of the recording at `path`, read in the background.
    pub fn strength(&mut self, waker: &Waker, file: &Path) -> Option<&[f32]> {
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
pub fn target(p: &Project, s: &ViewState) -> Option<(usize, usize)> {
    editor_pane::region_for(p, s, |r| r.audio.is_some())
}

pub fn mode_of(p: &Project, t: usize, r: usize) -> Option<FlexMode> {
    Some(flex_edit::audio_of(p, t, r)?.flex.as_ref()?.mode)
}

/// Shows `view`, turning Flex on for the region when the view needs it (which changes no
/// sound until something is moved).
pub fn set_view(p: &mut Project, s: &mut ViewState, (t, r): (usize, usize), view: View) {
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

/// More or fewer transients; hand edits of them are dropped.
pub fn set_sensitivity(p: &mut Project, (t, r): (usize, usize), sensitivity: f32) {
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

/// The note values Quantize moves the hits to, in beats.
pub const QUANTIZE_GRIDS: [(&str, f64); 4] =
    [("1/4", 1.0), ("1/8", 0.5), ("1/16", 0.25), ("1/32", 0.125)];

/// Gives the region the gain and direction, when either is new.
pub fn set_gain_reverse(p: &mut Project, (t, r): (usize, usize), gain_db: f32, reverse: bool) {
    let params = &mut p.tracks[t].regions[r].params;
    if params.gain_db == gain_db && params.reverse == reverse {
        return;
    }
    params.gain_db = gain_db.clamp(MIN_REGION_GAIN, MAX_REGION_GAIN);
    params.reverse = reverse;
    p.song_rev += 1;
}

/// Whether the region plays only part of its recording.
pub fn trimmed(p: &Project, (t, r): (usize, usize)) -> bool {
    flex_edit::audio_of(p, t, r).is_some_and(|a| a.plays_part())
}

/// How many transients the region's edit finds, from 0 to 1.
pub fn sensitivity(p: &Project, (t, r): (usize, usize)) -> f32 {
    flex_edit::audio_of(p, t, r)
        .and_then(|a| a.flex.as_ref())
        .map_or(0.5, |f| f.sensitivity)
}

/// Reset Markers: takes every Flex marker of the region away.
pub fn reset_markers(p: &mut Project, (t, r): (usize, usize)) {
    let region = &mut p.tracks[t].regions[r];
    if let Some(f) = region.audio.as_mut().and_then(|a| a.flex.as_mut()) {
        f.markers.clear();
        p.song_rev += 1;
    }
}

/// Remove Flex Edits: the region plays its recording again, in the Track view.
pub fn remove_flex(s: &mut ViewState, (t, r): (usize, usize)) {
    s.flex.remove_later(t, r);
    s.audio_editor.view = View::Track;
}

/// Takes the key of the project as the scale to correct to, when the key is another.
pub fn follow_key(p: &Project, s: &mut ViewState) {
    if s.audio_editor.key != Some(p.key) {
        s.audio_editor.key = Some(p.key);
        (s.audio_editor.root, s.audio_editor.scale) = crate::scales::of_key(p.key);
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests;
