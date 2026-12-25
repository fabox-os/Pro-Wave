//! Crest, the note editor for audio (View > Show Flex Editor): the notes Flex Pitch hears in the
//! selected audio region, drawn as bars on a pitch grid (time across, pitch up). Drag a note up
//! or down to move its pitch by whole semitones; double-click a note to put it on the nearest
//! note of the project's key; right-click it to take its change away.
//!
//! The changes are the region's Flex Pitch moves (`FlexEdit::pitch`, saved with the project). The
//! sound is made from them in the background like every Flex edit (see `flex_edit.rs`), so
//! playback plays the made file and nothing new runs on the audio thread; while a note is being
//! dragged the sound is made once it is let go, not for every position on the way there.
use crate::flex_edit;
pub use crate::model::Project;
use crate::ViewState;
use prowave_engine::DetectedNote;
use std::path::PathBuf;

mod grid;
pub use grid::{
    apply, note_name, pitch_now, placed_notes, set_shift, shift_of, snap, Grid, MARGIN,
};

/// The height of one semitone on the grid, in points.
pub const ROW_H: f32 = 14.0;

/// The notes found for one region.
pub struct Heard {
    track: usize,
    region: usize,
    /// The recording they were found in, to check it is still the same region.
    path: PathBuf,
    /// Detected boundaries are in source time, independent of marker edits.
    pub result: Result<Vec<DetectedNote>, String>,
}

#[derive(Clone, Copy)]
pub struct NoteDrag {
    /// The widget being dragged, as the interface numbers it.
    pub id: u64,
    pub y: f32,
    pub pitch: f32,
}

impl NoteDrag {
    pub fn pitch_at(&self, y: f32) -> f32 {
        self.pitch + ((self.y - y) / ROW_H).round()
    }
}

/// The note editor's state.
#[derive(Default)]
pub struct CrestState {
    pub open: bool,
    pub heard: Option<Heard>,
    /// A note is being dragged.
    pub drag: Option<NoteDrag>,
}

impl CrestState {
    /// Stores the selected region's completed analysis for the Flex Pitch editor.
    pub fn set_notes(
        &mut self,
        track: usize,
        region: usize,
        path: PathBuf,
        result: Result<Vec<DetectedNote>, String>,
    ) {
        self.heard = Some(Heard {
            track,
            region,
            path,
            result,
        });
    }

    /// Whether Crest is holding a note drag and Flex rendering should wait.
    pub fn dragging(&self) -> bool {
        self.drag.is_some()
    }

    /// Lends the drag in progress to the Audio Track Editor's grid and takes it back.
    pub fn take_drag(&mut self) -> Option<NoteDrag> {
        self.drag.take()
    }

    pub fn put_drag(&mut self, drag: Option<NoteDrag>) {
        self.drag = drag;
    }

    /// The analysis of region `(t, r)` of the recording at `path`, when it is done.
    pub fn notes_of(
        &self,
        at: (usize, usize),
        path: &std::path::Path,
    ) -> Option<&Result<Vec<DetectedNote>, String>> {
        self.heard_for(at, path).map(|h| &h.result)
    }

    pub fn heard_for(&self, (t, r): (usize, usize), path: &std::path::Path) -> Option<&Heard> {
        self.heard
            .as_ref()
            .filter(|h| (h.track, h.region) == (t, r) && h.path == path)
    }
}

pub fn request_notes(p: &Project, s: &mut ViewState, (t, r): (usize, usize)) {
    if let Some(a) = flex_edit::audio_of(p, t, r) {
        if s.crest
            .heard_for((t, r), flex_edit::recording_path(a))
            .is_none()
        {
            flex_edit::start(p, s, t, r, flex_edit::Command::FindNotes);
        }
    }
}

/// The region the editor works on: the selected region, when it is audio.
pub fn target(p: &Project, s: &ViewState) -> Option<(usize, usize)> {
    let (t, r) = s.tracks.selected?;
    p.tracks.get(t)?.regions.get(r)?.audio.as_ref()?;
    Some((t, r))
}

/// View > Show Flex Editor: opens or closes the window; opening finds the notes of the selected
/// audio region.
pub fn toggle(p: &Project, s: &mut ViewState) {
    if s.crest.open {
        s.crest.open = false;
        s.crest.drag = None;
        return;
    }
    s.crest.open = true;
    if let Some(tgt) = target(p, s) {
        request_notes(p, s, tgt);
    }
}

/// Whether the menu entry can be chosen: an audio region is selected.
pub fn can_open(p: &Project, s: &ViewState) -> bool {
    s.crest.open || target(p, s).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::waker::Waker;

    #[test]
    fn notes_found_with_nothing_selected_are_kept() {
        let dir = tempfile::tempdir().unwrap();
        let wav = dir.path().join("a.wav");
        flex_edit::tests::write_clicks(&wav, &[0.5, 1.0], 2.0);
        let mut p = Project::empty();
        crate::import::import_audio(&mut p, &wav, &Waker::default()).unwrap();
        let t = p.tracks.len() - 1;
        let mut s = ViewState::default();
        s.tracks.selected = None;
        request_notes(&p, &mut s, (t, 0));
        let began = std::time::Instant::now();
        while s.flex.busy() {
            flex_edit::poll(&Waker::default(), false, &mut p, &mut s);
            assert!(began.elapsed().as_secs() < 30, "never finished");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let a = flex_edit::audio_of(&p, t, 0).expect("audio");
        let path = flex_edit::recording_path(a);
        assert!(s.crest.heard_for((t, 0), path).is_some());
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod flow_tests;
