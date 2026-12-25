//! What a cell of the grid shows, as both interfaces draw it.
use super::cell;
use super::control::{Queued, State};
use super::Mode;
use crate::model::Project;
use crate::rgb::Rgb;

/// One loop as the grid draws it.
pub struct Look<'a> {
    pub name: &'a str,
    pub mode: Mode,
    /// The region's colour, else the track's.
    pub color: Option<Rgb>,
    pub playing: bool,
    /// Waiting for its grid point: the cell blinks.
    pub queued: bool,
    /// How far through the loop the playhead is, from 0 to 1, while the transport runs.
    pub progress: Option<f32>,
}

/// The cell of `track` in `scene`; `None` for an empty one.
pub fn look<'a>(p: &'a Project, live: &State, track: usize, scene: u8) -> Option<Look<'a>> {
    let loop_cell = cell(p, track, scene)?;
    let row = live.row(track);
    let playing = row.playing.filter(|(playing, _)| *playing == scene);
    let queued = match row.queued {
        Some(Queued::Start { scene: queued, .. }) => queued == scene,
        Some(Queued::Stop { .. }) => playing.is_some(),
        None => false,
    };
    let progress = playing.filter(|_| p.playing).map(|(_, origin)| {
        ((p.position_beats - origin).rem_euclid(loop_cell.beats) / loop_cell.beats) as f32
    });
    Some(Look {
        name: &loop_cell.region.name,
        mode: loop_cell.mode,
        color: loop_cell
            .region
            .params
            .color
            .or_else(|| p.tracks.get(track).map(|t| t.color)),
        playing: playing.is_some(),
        queued,
        progress,
    })
}

/// Whether a blinking cell is lit, `seconds` after the interface started.
pub fn blink_on(seconds: f64) -> bool {
    (seconds * 4.0).fract() < 0.5
}
