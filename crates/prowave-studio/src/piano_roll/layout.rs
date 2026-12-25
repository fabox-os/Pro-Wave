//! Where the parts of the Piano Roll lie, right of its inspector, and where a beat and a pitch
//! fall in the grid. Coordinates are the interface's own points.
use crate::model::Note;

use super::PianoView;

/// A rectangle in points. Its size can be negative where the editor has no room.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Area {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Area {
    pub fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    pub fn right(&self) -> f32 {
        self.x + self.w
    }

    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }

    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.right() && y >= self.y && y < self.bottom()
    }
}

/// The sizes each interface draws the Piano Roll with.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sizes {
    /// Width of the piano keys.
    pub keys_w: f32,
    pub ruler_h: f32,
    /// Height of the strip with the region's name, under the ruler.
    pub strip_h: f32,
    /// Width of the scrollbars.
    pub bar: f32,
    /// Height of the lane under the notes.
    pub lane_h: f32,
    /// Between the horizontal scrollbar and the lane.
    pub lane_gap: f32,
}

/// The parts of the editor.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Areas {
    /// Everything right of the inspector.
    pub editor: Area,
    pub keys: Area,
    pub grid: Area,
    pub hbar: Area,
    pub vbar: Area,
    /// The lane under the notes, and the name of what it shows left of it.
    pub lane: Area,
    pub lane_label: Area,
    pub ruler: Area,
    /// The strip over the grid with the region's name.
    pub strip: Area,
}

impl Areas {
    pub fn new(editor: Area, z: Sizes) -> Self {
        let top = editor.y + z.ruler_h + z.strip_h;
        let lower = editor.bottom() - z.bar - z.lane_h - z.lane_gap;
        let keys = Area::new(editor.x, top, z.keys_w, lower - top);
        let grid = Area::new(
            keys.right(),
            top,
            editor.right() - z.bar - keys.right(),
            lower - top,
        );
        let hbar = Area::new(grid.x, grid.bottom(), grid.w, z.bar);
        let vbar = Area::new(grid.right(), grid.y, editor.right() - grid.right(), grid.h);
        let lane_top = hbar.bottom() + z.lane_gap;
        let lane = Area::new(grid.x, lane_top, grid.w, editor.bottom() - lane_top);
        let lane_label = Area::new(keys.x, lane_top, keys.w, lane.h);
        let ruler = Area::new(grid.x, editor.y, editor.right() - grid.x, z.ruler_h);
        let strip = Area::new(grid.x, ruler.bottom(), ruler.w, grid.y - ruler.bottom());
        Self {
            editor,
            keys,
            grid,
            hbar,
            vbar,
            lane,
            lane_label,
            ruler,
            strip,
        }
    }
}

/// The grid as the view shows it: what turns a point into a beat and a pitch and back.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Geo {
    pub grid: Area,
    pub beat_px: f32,
    pub key_h: f32,
    pub scroll_x: f32,
    pub scroll_y: f32,
    /// The Snap step, in beats.
    pub step: f32,
}

/// How near a note's right end a press resizes it, in points.
const EDGE: f32 = 10.0;

impl Geo {
    pub fn new(grid: Area, v: &PianoView, step: f32) -> Self {
        Self {
            grid,
            beat_px: v.beat_px,
            key_h: v.key_h,
            scroll_x: v.scroll_x,
            scroll_y: v.scroll_y,
            step,
        }
    }

    pub fn x_of(&self, beat: f32) -> f32 {
        self.grid.x + beat * self.beat_px - self.scroll_x
    }

    /// The top of the row of `pitch`.
    pub fn y_of(&self, pitch: i32) -> f32 {
        self.grid.y + (127 - pitch) as f32 * self.key_h - self.scroll_y
    }

    pub fn beat_at(&self, x: f32) -> f32 {
        (x - self.grid.x + self.scroll_x) / self.beat_px
    }

    pub fn pitch_at(&self, y: f32) -> i32 {
        (127 - ((y - self.grid.y + self.scroll_y) / self.key_h).floor() as i32).clamp(0, 127)
    }

    /// Where a note starting at `start`, `len` beats long, is drawn.
    pub fn bar_of(&self, start: f32, len: f32, pitch: i32) -> Area {
        Area::new(
            self.x_of(start),
            self.y_of(pitch) + 1.0,
            (len * self.beat_px).max(3.0),
            self.key_h - 2.0,
        )
    }

    pub fn note(&self, n: &Note) -> Area {
        self.bar_of(n.start, n.len, i32::from(n.pitch))
    }

    /// Whether any of `a` shows in the grid.
    pub fn shows(&self, a: &Area) -> bool {
        a.right() >= self.grid.x
            && a.x <= self.grid.right()
            && a.bottom() >= self.grid.y
            && a.y <= self.grid.bottom()
    }

    /// How near a note's right end a press resizes it, in beats.
    pub fn edge_beats(&self) -> f32 {
        EDGE / self.beat_px
    }

    /// The pitches with a row in the grid, lowest and highest.
    pub fn pitches(&self) -> (i32, i32) {
        (
            self.pitch_at(self.grid.bottom()),
            self.pitch_at(self.grid.y),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EGUI: Sizes = Sizes {
        keys_w: 48.0,
        ruler_h: 22.0,
        strip_h: 18.0,
        bar: 12.0,
        lane_h: 72.0,
        lane_gap: 4.0,
    };

    #[test]
    fn the_parts_fill_the_editor() {
        let a = Areas::new(Area::new(240.0, 10.0, 960.0, 400.0), EGUI);
        assert_eq!(a.keys, Area::new(240.0, 50.0, 48.0, 272.0));
        assert_eq!(a.grid, Area::new(288.0, 50.0, 900.0, 272.0));
        assert_eq!(a.hbar, Area::new(288.0, 322.0, 900.0, 12.0));
        assert_eq!(a.vbar, Area::new(1188.0, 50.0, 12.0, 272.0));
        assert_eq!(a.lane, Area::new(288.0, 338.0, 900.0, 72.0));
        assert_eq!(a.lane_label, Area::new(240.0, 338.0, 48.0, 72.0));
        assert_eq!(a.ruler, Area::new(288.0, 10.0, 912.0, 22.0));
        assert_eq!(a.strip, Area::new(288.0, 32.0, 912.0, 18.0));
    }

    #[test]
    fn a_point_of_the_grid_reads_back_as_its_beat_and_pitch() {
        let v = PianoView {
            beat_px: 32.0,
            key_h: 10.0,
            scroll_x: 16.0,
            scroll_y: 100.0,
            ..PianoView::default()
        };
        let geo = Geo::new(Area::new(50.0, 40.0, 500.0, 200.0), &v, 0.25);
        assert_eq!(geo.beat_at(geo.x_of(3.5)), 3.5);
        for pitch in [0, 60, 127] {
            assert_eq!(geo.pitch_at(geo.y_of(pitch) + 5.0), pitch);
        }
        assert_eq!(geo.pitch_at(-1e6), 127);
        assert_eq!(geo.pitch_at(1e6), 0);
    }
}
