//! The Smart Tempo Editor: the beats found in a region (or in several tracks heard together)
//! over the waveform, with the tempo curve under it. A click adds a beat, a drag moves one, a
//! right-click deletes one and a double-click makes one the downbeat; ×2 ÷2 fix a tempo read
//! as twice or half. The project (or the region) is then made to follow the beats.
use crate::smart_tempo_beats::Beats;
use crate::smart_tempo_canvas::CanvasView;
use prowave_engine::Analysis;
use std::path::PathBuf;
use std::sync::mpsc::Receiver;

pub mod actions;
pub mod ops;

/// The multitrack analysis: tracks heard together.
#[derive(Default)]
pub struct Multi {
    /// Tracks left out.
    pub excluded: Vec<usize>,
    pub job: Option<Receiver<Result<Analysis, String>>>,
    /// The loudness curve of the tracks together, from the start of the song.
    pub strength: Vec<f32>,
    /// Beats in seconds from the start of the song.
    pub beats: Beats,
}

/// The Smart Tempo Editor.
#[derive(Default)]
pub struct Editor {
    /// The region shown, and the file it was analysed from.
    pub target: Option<(usize, usize, PathBuf)>,
    /// The beats found, in seconds into the file.
    pub found: Beats,
    pub confidence: f64,
    /// Whether the analysis is still running.
    pub waiting: bool,
    /// Shown in its own window (Window > Smart Tempo, or a region's menu).
    pub window: bool,
    /// Whether the editor shows the multitrack analysis.
    pub multitrack: bool,
    pub multi: Multi,
    /// Points per second; 0 fits everything.
    pub zoom: f32,
    /// Where the picture is scrolled and what is selected in it.
    pub view: CanvasView,
}

impl Editor {
    /// The beats on show: the region's, or those of the tracks heard together.
    pub fn beats_mut(&mut self) -> &mut Beats {
        if self.multitrack {
            &mut self.multi.beats
        } else {
            &mut self.found
        }
    }

    /// Whether the editor shows region `region` of track `track`, playing the file at `path`.
    pub fn shows(&self, track: usize, region: usize, path: &std::path::Path) -> bool {
        self.target
            .as_ref()
            .is_some_and(|(t, r, f)| (*t, *r) == (track, region) && f == path)
    }

    /// The beats of the region as edited.
    pub fn edited_beats(&self) -> Vec<f64> {
        self.found.edited()
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests;
