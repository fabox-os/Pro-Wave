//! Piano Roll (Logic Pro: Piano Roll editor): editor tabs, local toolbar, the left inspector
//! (Time Quantize, Scale Quantize, Velocity), piano keys, ruler with the region strip, and
//! the note grid.
//!
//! Select (click, Shift-click, marquee), move (time and pitch, with Snap), resize from the
//! right edge, create, delete (Del or right-click), keyboard nudging, the Pointer, Pencil, Brush
//! and Velocity tools, Time Quantize with Strength, Swing and Q-Flam, Scale Quantize, zoom and
//! scrolling. Edits go to the project and reach the engine when the mouse is released. The lane
//! under the notes is in `piano_lane`, the Time Handles in `piano_handles`.
//!
//! Both interfaces draw it and hand their pointer and keys to this module: [`layout`] places the
//! parts and the beats, [`gesture`] is the pointer, [`edit`] the menus and inspector, [`keys`]
//! the editor's keys, [`view`] the scrolling and zoom, [`content`] what is shown.
pub mod content;
pub mod edit;
pub mod gesture;
pub mod keys;
pub mod layout;
mod view;

use crate::model::Note;
pub use crate::model::Project;
pub use crate::model::TrackKind;
use crate::note_select;
use crate::piano_extras::PianoExtras;
use crate::piano_handles;
use crate::piano_lane;
use crate::piano_quantize;
use crate::tracks_area::snap_step;
use crate::tracks_area::Snap;
use crate::ViewState;
pub use layout::{Area, Areas, Geo, Sizes};

/// Live notes the Piano Roll wants to play; `main` forwards them to the engine.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Audition {
    On {
        pitch: u8,
        vel: u8,
        track: u16,
    },
    Off {
        pitch: u8,
    },
    /// A controller played live on a track: its number (128 is the pitch bend) and value.
    Control {
        track: u16,
        number: u8,
        value: u16,
    },
}

/// The tools' names, in the toolbar's order.
pub const TOOL_NAMES: [&str; 4] = ["Pointer", "Pencil", "Brush", "Velocity"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    Pointer,
    Pencil,
    /// Paints a note into every grid cell the pointer passes.
    Brush,
    /// Dragging a note up or down changes its velocity.
    Velocity,
}

pub enum Drag {
    None,
    /// Pencil: a note was just created; dragging sets its length.
    Create {
        index: usize,
    },
    Move {
        anchor_beat: f32,
        anchor_pitch: i32,
        orig: Vec<(usize, f32, u8)>,
    },
    Resize {
        anchor_beat: f32,
        orig: Vec<(usize, f32)>,
    },
    Marquee {
        from: [f32; 2],
    },
    Brush {
        beat: f32,
    },
    Velocity {
        anchor_y: f32,
        orig: Vec<(usize, u8)>,
    },
}

pub struct PianoView {
    pub tool: Tool,
    /// Pitch currently sounding because of the mouse (key press or note edit).
    pub held: Option<u8>,
    /// Fit the region to the width of the editor on the next frame.
    pub fit: bool,
    /// The lane under the notes.
    pub lane: piano_lane::LaneState,
    pub extras: PianoExtras,
    pub handles: piano_handles::Handles,
    /// Keep `held` sounding until this time even if the mouse is up (click-created notes).
    pub release_at: Option<f64>,
    pub beat_px: f32,
    pub key_h: f32,
    pub scroll_x: f32,
    pub scroll_y: f32,
    pub selected: Vec<usize>,
    /// The region `selected` indexes into, which the two views of the editor share.
    pub selected_for: Option<(usize, usize)>,
    /// The Piano Roll was clicked last (Logic's key focus), so it takes the editing keys.
    pub key_focus: bool,
    /// An Edit menu command to run on the notes in the next frame.
    pub command: Option<note_select::NoteCommand>,
    /// Notes copied or cut here.
    pub clipboard: Vec<Note>,
    pub quantize: piano_quantize::Settings,
    pub scale_root: Option<u8>,
    pub scale_mode: usize,
    pub new_velocity: u8,
    pub drag: Drag,
    pub centered_for: Option<(usize, usize)>,
    /// Edits waiting for the mouse to be released before the engine song is rebuilt.
    pub dirty: bool,
}

impl Tool {
    /// The tools in the toolbar's order.
    pub const ALL: [Tool; 4] = [Tool::Pointer, Tool::Pencil, Tool::Brush, Tool::Velocity];
}

impl Default for PianoView {
    fn default() -> Self {
        Self {
            tool: Tool::Pointer,
            held: None,
            fit: true,
            lane: Default::default(),
            extras: Default::default(),
            handles: Default::default(),
            release_at: None,
            beat_px: 64.0,
            key_h: 12.0,
            scroll_x: 0.0,
            scroll_y: 0.0,
            selected: Vec::new(),
            selected_for: None,
            key_focus: false,
            command: None,
            clipboard: Vec::new(),
            quantize: Default::default(),
            scale_root: None,
            scale_mode: 0,
            new_velocity: 100,
            drag: Drag::None,
            centered_for: None,
            dirty: false,
        }
    }
}

impl PianoView {
    #[cfg(any(test, feature = "test-support"))]
    pub fn set_fit(&mut self, fit: bool) {
        self.fit = fit;
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn fits_next(&self) -> bool {
        self.fit
    }

    /// Fits the region to the width of the editor on the next frame.
    pub fn fit_next(&mut self) {
        self.fit = true;
    }
}

/// Starts, switches or stops the audition note; `pitch = None` releases.
pub fn audition(
    out: &mut Vec<Audition>,
    held: &mut Option<u8>,
    pitch: Option<u8>,
    vel: u8,
    track: u16,
) {
    if *held == pitch {
        return;
    }
    if let Some(old) = *held {
        out.push(Audition::Off { pitch: old });
    }
    if let Some(pitch) = pitch {
        out.push(Audition::On { pitch, vel, track });
    }
    *held = pitch;
}

/// Once the button is up, lets go of the note the pointer sounds, a click's after a moment.
/// Returns whether it still sounds and this has to be asked again.
pub fn release_audition(out: &mut Vec<Audition>, v: &mut PianoView, down: bool, now: f64) -> bool {
    if v.held.is_none() || down {
        return false;
    }
    match v.release_at {
        Some(t) if now < t => true,
        _ => {
            audition(out, &mut v.held, None, 0, 0);
            v.release_at = None;
            false
        }
    }
}

/// Swaps the docked view with the floating window's, keeping in place what the two share: the
/// selection, the clipboard, key focus and a waiting command. Called before and after what the
/// window does, so that the same code serves both.
pub fn swap_views(s: &mut ViewState) {
    let (dock, window) = (&mut s.piano, &mut s.editors.piano_view);
    std::mem::swap(dock, window);
    std::mem::swap(&mut dock.selected, &mut window.selected);
    std::mem::swap(&mut dock.selected_for, &mut window.selected_for);
    std::mem::swap(&mut dock.clipboard, &mut window.clipboard);
    std::mem::swap(&mut dock.key_focus, &mut window.key_focus);
    std::mem::swap(&mut dock.command, &mut window.command);
}

impl PianoView {
    /// The floating window's view as it opens: the docked view's tool, settings and row
    /// height, on no region yet, so that it centres and fits on its own size.
    pub fn for_window(dock: &PianoView) -> Self {
        Self {
            tool: dock.tool,
            lane: piano_lane::LaneState {
                param: dock.lane.param,
                ..Default::default()
            },
            extras: dock.extras.choices(),
            key_h: dock.key_h,
            quantize: dock.quantize,
            scale_root: dock.scale_root,
            scale_mode: dock.scale_mode,
            new_velocity: dock.new_velocity,
            ..Default::default()
        }
    }
}

/// The region the editor shows: the selected MIDI region, else the first one of the track.
pub fn target_region(p: &Project, s: &ViewState) -> Option<(usize, usize)> {
    if let Some((t, r)) = s.tracks.selected {
        if p.tracks
            .get(t)
            .is_some_and(|tr| tr.kind != TrackKind::Audio && r < tr.regions.len())
        {
            return Some((t, r));
        }
    }
    let t = p.selected_track.min(p.tracks.len().checked_sub(1)?);
    let tr = &p.tracks[t];
    (tr.kind != TrackKind::Audio && !tr.regions.is_empty()).then_some((t, 0))
}

/// Snap step in beats for the Piano Roll. Smart follows the zoom, like Logic's; when zoomed
/// out it falls back to the signature's beat (an eighth in 6/8).
pub fn piano_step(snap: Snap, beat_px: f32, beats_per_bar: f64, beat_unit: f64) -> f32 {
    match snap {
        Snap::Smart => match beat_px {
            x if x >= 160.0 => 0.0625,
            x if x >= 80.0 => 0.125,
            x if x >= 24.0 => 0.25,
            _ => beat_unit as f32,
        },
        other => snap_step(other, beat_px, beats_per_bar, beat_unit) as f32,
    }
}

/// Pixels a page-follow leaves between the view's left edge and the playhead.
const FOLLOW_MARGIN: f32 = 8.0;

/// The horizontal scroll that keeps the playhead on screen while the transport plays or records.
/// `playhead_px` is the playhead in content pixels (beats times the beat width). While it is in
/// the view, the scroll is unchanged; once it leaves the view on either side, the view pages so
/// the playhead sits near its left edge, as Logic's Page follow does. The caller clamps the result
/// to the content.
pub fn follow_scroll(scroll_x: f32, view_w: f32, playhead_px: f32) -> f32 {
    if !(scroll_x.is_finite() && view_w.is_finite() && playhead_px.is_finite()) {
        return scroll_x;
    }
    if playhead_px >= scroll_x && playhead_px <= scroll_x + view_w {
        scroll_x
    } else {
        (playhead_px - FOLLOW_MARGIN).max(0.0)
    }
}

/// Shortest a scrollbar thumb is drawn, so it stays easy to grab.
const MIN_THUMB: f32 = 24.0;

/// Length of a scrollbar thumb on a bar `track` long, for a `view` of `content`. Never shorter
/// than [`MIN_THUMB`] unless the bar itself is, and never longer than the bar: a panel dragged
/// very small must not crash the editor.
pub fn thumb_len(track: f32, view: f32, content: f32) -> f32 {
    let track = track.max(0.0);
    let share = if content > 0.0 { view / content } else { 1.0 };
    let len = track * share;
    if len.is_finite() {
        len.clamp(MIN_THUMB.min(track), track)
    } else {
        track
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zoomed_out_smart_snap_uses_the_signature_beat() {
        assert_eq!(piano_step(Snap::Smart, 10.0, 4.0, 1.0), 1.0);
        assert_eq!(piano_step(Snap::Smart, 10.0, 3.0, 0.5), 0.5);
        assert_eq!(piano_step(Snap::Smart, 100.0, 3.0, 0.5), 0.125);
        assert_eq!(piano_step(Snap::Beat, 100.0, 3.0, 0.5), 0.5);
    }

    #[test]
    fn follow_keeps_the_view_while_the_playhead_is_visible() {
        // Visible range is [100, 500]; a playhead inside it changes nothing.
        assert_eq!(follow_scroll(100.0, 400.0, 300.0), 100.0);
        assert_eq!(follow_scroll(100.0, 400.0, 100.0), 100.0);
        assert_eq!(follow_scroll(100.0, 400.0, 500.0), 100.0);
    }

    #[test]
    fn follow_pages_forward_when_the_playhead_leaves_the_right_edge() {
        // Issue 150: once the playhead passes the visible range the view must page to it.
        let scroll = follow_scroll(100.0, 400.0, 900.0);
        assert_eq!(scroll, 900.0 - FOLLOW_MARGIN);
        // And the playhead is then on screen.
        assert!((scroll..=scroll + 400.0).contains(&900.0));
    }

    #[test]
    fn follow_pages_back_when_the_playhead_is_before_the_view() {
        // A loop back or a locate to the left.
        assert_eq!(
            follow_scroll(800.0, 400.0, 50.0),
            (50.0 - FOLLOW_MARGIN).max(0.0)
        );
        assert_eq!(follow_scroll(800.0, 400.0, 2.0), 0.0);
    }

    #[test]
    fn follow_ignores_a_non_finite_playhead() {
        assert_eq!(follow_scroll(120.0, 400.0, f32::NAN), 120.0);
        assert_eq!(follow_scroll(120.0, f32::INFINITY, 300.0), 120.0);
    }

    #[test]
    fn a_scrollbar_shorter_than_its_thumb_does_not_crash() {
        // The crash report: a 23 px scrollbar, thumb at least 24 px.
        assert_eq!(thumb_len(23.0, 100.0, 2000.0), 23.0);
        assert_eq!(thumb_len(0.0, 100.0, 2000.0), 0.0);
        assert_eq!(thumb_len(-5.0, 100.0, 2000.0), 0.0);
        // Normal sizes: proportional, with the minimum, never past the bar.
        assert_eq!(thumb_len(400.0, 100.0, 200.0), 200.0);
        assert_eq!(thumb_len(400.0, 1.0, 10_000.0), MIN_THUMB);
        assert_eq!(thumb_len(400.0, 500.0, 200.0), 400.0);
        // Nothing to scroll, or no size yet.
        assert_eq!(thumb_len(400.0, 0.0, 0.0), 400.0);
        assert_eq!(thumb_len(400.0, f32::NAN, 200.0), 400.0);
    }
}
