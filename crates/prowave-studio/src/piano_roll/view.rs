//! Keeping the view of the grid in step: which region it shows, fitting, zooming, scrolling and
//! following the playhead.
use crate::model::Note;

use super::{follow_scroll, PianoView};

/// The narrowest and widest a beat gets with the menus, the sliders and the wheel.
const BEAT_PX: (f32, f32) = (12.0, 400.0);
/// The lowest and highest a row of the keyboard gets with the slider.
const KEY_H: (f32, f32) = (6.0, 24.0);
/// Beats past the region's end that the view scrolls to.
const PAST_END: f32 = 2.0;

impl PianoView {
    /// Drops selected notes that are gone, and on another region centres on its notes, fits it
    /// and drops the selection.
    pub fn open_region(&mut self, at: (usize, usize), notes: &[Note], grid_h: f32) {
        let len = notes.len();
        self.selected.retain(|i| *i < len);
        if self.centered_for != Some(at) {
            self.centered_for = Some(at);
            self.fit = true;
            let (lo, hi) = notes
                .iter()
                .fold((127u8, 0u8), |(a, b), n| (a.min(n.pitch), b.max(n.pitch)));
            let mid = if notes.is_empty() {
                60.0
            } else {
                (lo as f32 + hi as f32) / 2.0
            };
            self.scroll_y = (127.0 - mid) * self.key_h - grid_h / 2.0;
            self.scroll_x = 0.0;
            // The other view of the same region may hold a selection, which stays.
            if self.selected_for != Some(at) {
                self.selected.clear();
            }
        }
        self.selected_for = Some(at);
    }

    /// Fits the region to the width of the grid, when that was asked for.
    pub fn apply_fit(&mut self, grid_w: f32, len_beats: f32) {
        if self.fit {
            self.fit = false;
            self.beat_px = ((grid_w - 16.0) / len_beats.max(1.0)).clamp(BEAT_PX.0, BEAT_PX.1);
            self.scroll_x = 0.0;
        }
    }

    /// The wheel over the editor, in points: up and down, with Shift along the song, and with
    /// Command or Control a horizontal zoom.
    pub fn wheel(&mut self, (dx, dy): (f32, f32), command: bool, shift: bool) {
        if command && dy != 0.0 {
            self.beat_px = (self.beat_px * (1.0 + dy * 0.003)).clamp(BEAT_PX.0, BEAT_PX.1);
        } else if shift {
            self.scroll_x -= dy + dx;
        } else {
            self.scroll_x -= dx;
            self.scroll_y -= dy;
        }
    }

    pub fn zoom_in(&mut self) {
        self.beat_px = (self.beat_px * 1.25).min(BEAT_PX.1);
    }

    pub fn zoom_out(&mut self) {
        self.beat_px = (self.beat_px / 1.25).max(BEAT_PX.0);
    }

    /// Zooms along the song by `factor`, keeping the beat `from_left` points right of the
    /// grid's left edge where it is.
    pub fn zoom_around(&mut self, factor: f32, from_left: f32) {
        let before = self.beat_px;
        self.beat_px = (self.beat_px * factor).clamp(BEAT_PX.0, BEAT_PX.1);
        let beat = (from_left + self.scroll_x) / before;
        self.scroll_x = (beat * self.beat_px - from_left).max(0.0);
    }

    /// Where the horizontal zoom slider stands, 0 to 1 (a logarithmic scale).
    pub fn horizontal_zoom(&self) -> f32 {
        let (lo, hi) = (BEAT_PX.0.ln(), BEAT_PX.1.ln());
        ((self.beat_px.ln() - lo) / (hi - lo)).clamp(0.0, 1.0)
    }

    pub fn set_horizontal_zoom(&mut self, n: f32) {
        let (lo, hi) = (BEAT_PX.0.ln(), BEAT_PX.1.ln());
        self.beat_px = (lo + n * (hi - lo)).exp();
    }

    /// Where the vertical zoom slider stands.
    pub fn vertical_zoom(&self) -> f32 {
        (self.key_h - KEY_H.0) / (KEY_H.1 - KEY_H.0)
    }

    pub fn set_vertical_zoom(&mut self, n: f32) {
        self.key_h = KEY_H.0 + n * (KEY_H.1 - KEY_H.0);
    }

    /// How far the content reaches: across and down.
    pub fn content(&self, grid_w: f32, len_beats: f32) -> (f32, f32) {
        (
            ((len_beats + PAST_END) * self.beat_px).max(grid_w),
            128.0 * self.key_h,
        )
    }

    /// Keeps the scroll down within the keyboard.
    pub fn clamp_down(&mut self, grid_h: f32) {
        self.scroll_y = self
            .scroll_y
            .clamp(0.0, (128.0 * self.key_h - grid_h).max(0.0));
    }

    /// Keeps both scroll positions within the content.
    pub fn clamp_scroll(&mut self, (grid_w, grid_h): (f32, f32), len_beats: f32) {
        let (w, h) = self.content(grid_w, len_beats);
        self.scroll_y = self.scroll_y.clamp(0.0, (h - grid_h).max(0.0));
        self.scroll_x = self.scroll_x.clamp(0.0, (w - grid_w).max(0.0));
    }

    /// While the transport plays or records, the view follows the playhead (see
    /// [`follow_scroll`]). `position` is in beats from the region's start.
    pub fn follow(&mut self, moving: bool, position: f64, len_beats: f32, grid_w: f32) {
        if moving && (0.0..=f64::from(len_beats)).contains(&position) {
            self.scroll_x = follow_scroll(self.scroll_x, grid_w, position as f32 * self.beat_px);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(pitch: u8) -> Note {
        Note {
            pitch,
            len: 1.0,
            ..Note::default()
        }
    }

    #[test]
    fn another_region_is_centred_fitted_and_unselected_the_same_one_is_not() {
        let mut v = PianoView::default();
        let notes = [note(60), note(72)];
        v.open_region((0, 0), &notes, 120.0);
        assert_eq!(v.scroll_y, (127.0 - 66.0) * v.key_h - 60.0);
        v.apply_fit(400.0, 8.0);
        assert_eq!(v.beat_px, 48.0);
        v.selected = vec![1, 7];
        v.scroll_y = 3.0;
        v.open_region((0, 0), &notes, 120.0);
        assert_eq!((v.selected.as_slice(), v.scroll_y), (&[1][..], 3.0));
        v.open_region((1, 0), &notes, 120.0);
        assert!(v.selected.is_empty() && v.scroll_y > 3.0);
    }

    #[test]
    fn a_second_view_of_the_region_keeps_its_selection() {
        let mut v = PianoView {
            selected: vec![0],
            selected_for: Some((0, 0)),
            ..PianoView::default()
        };
        v.open_region((0, 0), &[note(60)], 100.0);
        assert_eq!(v.selected, [0]);
    }

    #[test]
    fn the_sliders_and_the_wheel_stay_in_range() {
        let mut v = PianoView::default();
        v.set_horizontal_zoom(0.0);
        assert!((v.beat_px - 12.0).abs() < 1e-3);
        v.set_horizontal_zoom(1.0);
        assert!((v.beat_px - 400.0).abs() < 1e-2);
        v.set_vertical_zoom(0.5);
        assert_eq!((v.key_h, v.vertical_zoom()), (15.0, 0.5));
        v.beat_px = 100.0;
        v.wheel((0.0, 10_000.0), true, false);
        assert_eq!(v.beat_px, 400.0);
        v.wheel((0.0, 30.0), false, false);
        assert_eq!(v.scroll_y, -30.0);
        v.clamp_down(100.0);
        assert_eq!(v.scroll_y, 0.0);
        v.wheel((5.0, -40.0), false, true);
        assert_eq!(v.scroll_x, 35.0);
        v.clamp_scroll((200.0, 100.0), 1.0);
        assert_eq!(v.scroll_x, 35.0);
    }

    #[test]
    fn a_pinch_keeps_the_beat_under_it() {
        let mut v = PianoView {
            beat_px: 50.0,
            scroll_x: 100.0,
            ..PianoView::default()
        };
        v.zoom_around(2.0, 40.0);
        assert_eq!(v.beat_px, 100.0);
        assert_eq!((40.0 + v.scroll_x) / v.beat_px, 2.8);
    }
}
