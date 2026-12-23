//! Ripplegrid (Window > Ripplegrid): a grid of steps over the Drum Machine of the selected
//! track. Every pad is a row and every column a sixteenth note; a lit step is a note of the
//! pad's key (36 for pad 1, 37 for pad 2, ...) in a MIDI region of the track, so the timeline,
//! the Piano Roll and playback all see what the grid shows.
//!
//! Click an empty step to switch it on and drag to paint more; click a lit step to switch it
//! off (and drag to clear more); turn the mouse wheel over a lit step for its velocity. The
//! region is the selected plain MIDI region of the track, or else its first one; a track with
//! none gets one at bar 1 when the first step is switched on.
use crate::model::Note;
pub use crate::model::Project;
#[cfg(test)]
pub use crate::model::TrackKind;
use crate::ViewState;
use prowave_engine::drum_machine::FIRST_KEY;

/// The Ripplegrid window.
pub struct RippleState {
    pub open: bool,
    /// Steps shown, one of [`STEP_COUNTS`].
    pub steps: usize,
    /// The bank of 16 pads shown.
    pub bank: usize,
    /// While the mouse is down on the grid: whether it is painting steps on (or off), and the
    /// last cell it did that to.
    pub paint: Option<(bool, (usize, usize))>,
    /// A change was made while the mouse was down: the engine's song is rebuilt when it comes up.
    pub dirty: bool,
}

impl Default for RippleState {
    fn default() -> Self {
        Self {
            open: false,
            steps: 16,
            bank: 0,
            paint: None,
            dirty: false,
        }
    }
}

/// Window > Ripplegrid.
pub fn toggle(s: &mut ViewState) {
    s.ripple.open = !s.ripple.open;
}

pub const CELL_W: f32 = 26.0;

/// The index of the region the grid edits on track `ti`: the selected one when it is a plain MIDI
/// region, else the first plain one.
pub fn find_region(p: &Project, ti: usize, selected: Option<(usize, usize)>) -> Option<usize> {
    let track = p.tracks.get(ti)?;
    let plain = |r: &crate::model::Region| {
        r.audio.is_none() && r.generated.is_none() && r.aria.is_none() && r.folder.is_none()
    };
    if let Some((t, r)) = selected {
        if t == ti && track.regions.get(r).is_some_and(plain) {
            return Some(r);
        }
    }
    track.regions.iter().position(plain)
}

/// The note of step `k` of `pad` in `notes`, if it is on.
pub fn note_at(notes: &[Note], pad: usize, k: usize) -> Option<usize> {
    let pitch = FIRST_KEY + pad as u8;
    let at = k as f32 * STEP;
    notes
        .iter()
        .position(|n| n.pitch == pitch && (n.start - at).abs() < SLACK)
}

/// Switches step `k` of `pad` on or off in `notes`; returns whether anything changed.
pub fn set_step(notes: &mut Vec<Note>, pad: usize, k: usize, on: bool) -> bool {
    match (note_at(notes, pad, k), on) {
        (None, true) => {
            notes.push(Note {
                start: k as f32 * STEP,
                len: STEP,
                pitch: FIRST_KEY + pad as u8,
                vel: VELOCITY,
                ..Default::default()
            });
            notes.sort_by(|a, b| a.start.total_cmp(&b.start));
            true
        }
        (Some(i), false) => {
            notes.remove(i);
            true
        }
        _ => false,
    }
}

/// Makes region `ri` long enough to hold `steps` steps.
pub fn fit_region(p: &mut Project, ti: usize, ri: usize, steps: usize) {
    let Some(start_bar) = p
        .tracks
        .get(ti)
        .and_then(|t| t.regions.get(ri))
        .map(|r| r.start_bar)
    else {
        return;
    };
    let from = p.bar_to_beats(f64::from(start_bar) - 1.0);
    let need = from + steps as f64 * f64::from(STEP);
    let mut bars = 1.0_f32;
    while p.bar_to_beats(f64::from(start_bar) - 1.0 + f64::from(bars)) < need && bars < 1024.0 {
        bars += 1.0;
    }
    if let Some(r) = p.tracks.get_mut(ti).and_then(|t| t.regions.get_mut(ri)) {
        if r.len_bars < bars {
            r.len_bars = bars;
        }
    }
}

/// Where step `k` starts across the grid, in points (a wider gap every four steps).
pub fn step_x(k: usize) -> f32 {
    k as f32 * (CELL_W + GAP) + (k / 4) as f32 * GROUP_GAP
}

pub fn steps_width(steps: usize) -> f32 {
    step_x(steps.saturating_sub(1)) + CELL_W
}

/// One step, in quarter notes (a sixteenth note).
pub const STEP: f32 = 0.25;

/// The velocity of a step that is switched on.
const VELOCITY: u8 = 100;

/// How far a note may be from its step's start and still be that step's note, in quarter notes.
const SLACK: f32 = 0.02;

pub const GAP: f32 = 2.0;

const GROUP_GAP: f32 = 8.0;

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn a_step_is_a_note_of_its_pads_key_on_its_sixteenth() {
        let mut notes = Vec::new();
        assert!(set_step(&mut notes, 2, 5, true));
        assert_eq!(notes.len(), 1);
        assert_eq!(notes[0].pitch, FIRST_KEY + 2);
        assert_eq!(notes[0].start, 1.25);
        assert_eq!(note_at(&notes, 2, 5), Some(0));
        assert_eq!(note_at(&notes, 3, 5), None, "another pad");
        assert_eq!(note_at(&notes, 2, 6), None, "another step");
        // On again changes nothing; off removes it.
        assert!(!set_step(&mut notes, 2, 5, true));
        assert!(set_step(&mut notes, 2, 5, false));
        assert!(notes.is_empty());
        assert!(!set_step(&mut notes, 2, 5, false));
    }

    #[test]
    fn steps_stay_in_time_order_and_a_slightly_early_note_is_still_its_step() {
        let mut notes = vec![Note {
            start: 0.99,
            len: 0.25,
            pitch: FIRST_KEY,
            vel: 90,
            ..Default::default()
        }];
        assert_eq!(note_at(&notes, 0, 4), Some(0), "0.99 is step 4 (1.0)");
        set_step(&mut notes, 1, 0, true);
        set_step(&mut notes, 0, 8, true);
        let starts: Vec<f32> = notes.iter().map(|n| n.start).collect();
        assert_eq!(starts, vec![0.0, 0.99, 2.0]);
    }

    #[test]
    fn the_region_grows_to_hold_the_steps_and_never_shrinks() {
        let mut p = Project::demo();
        let ti = p
            .tracks
            .iter()
            .position(|t| t.kind == TrackKind::Instrument)
            .unwrap();
        let ri = p.add_empty_region(ti, 1.0).unwrap();
        p.tracks[ti].regions[ri].len_bars = 1.0;
        fit_region(&mut p, ti, ri, 64);
        assert!(p.tracks[ti].regions[ri].len_bars >= 4.0, "64 sixteenths");
        let long = p.tracks[ti].regions[ri].len_bars;
        fit_region(&mut p, ti, ri, 16);
        assert_eq!(p.tracks[ti].regions[ri].len_bars, long);
    }

    #[test]
    fn the_grid_edits_the_selected_plain_region_or_the_first() {
        let mut p = Project::demo();
        let ti = p
            .tracks
            .iter()
            .position(|t| t.kind == TrackKind::Instrument)
            .unwrap();
        p.tracks[ti].regions.clear();
        assert_eq!(find_region(&p, ti, None), None);
        let a = p.add_empty_region(ti, 1.0).unwrap();
        let b = p.add_empty_region(ti, 5.0).unwrap();
        assert_eq!(find_region(&p, ti, None), Some(a));
        assert_eq!(find_region(&p, ti, Some((ti, b))), Some(b));
        assert_eq!(find_region(&p, ti, Some((ti + 1, b))), Some(a));
    }

    #[test]
    fn a_group_of_four_steps_is_set_apart() {
        assert!(step_x(4) - step_x(3) > step_x(3) - step_x(2));
        assert!(steps_width(16) > 16.0 * CELL_W);
    }
}
