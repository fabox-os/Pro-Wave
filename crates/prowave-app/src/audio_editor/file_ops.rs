//! The interface of [`prowave_studio::audio_editor::file_ops`].
pub(crate) use prowave_studio::audio_editor::file_ops::*;

use crate::model::Project;
#[cfg(test)]
use crate::UiState;

/// Moves the anchor to `secs`. Unless the position is locked, the region moves so the anchor
/// stays where it was in the song.
pub(crate) fn move_anchor(p: &mut Project, at: At, secs: f64, locked: bool) {
    let Some((sr, total, _)) = extent(p, at) else {
        return;
    };
    let secs = secs.clamp(0.0, total);
    let was = anchor(p, at);
    let start = p.region_start_beats(&p.tracks[at.0].regions[at.1]);
    if !locked {
        let map = p.tempo_map();
        let moved = map.beat_at((map.seconds_at(start) + was - secs).max(0.0));
        let bar = p.beats_to_bar(moved) as f32 + 1.0;
        p.tracks[at.0].regions[at.1].start_bar = bar;
    }
    p.tracks[at.0].regions[at.1].extra.anchor = Some((secs * sr).round() as u64);
    p.song_rev += 1;
}

#[cfg(test)]
#[path = "file_ops_tests.rs"]
mod tests;
