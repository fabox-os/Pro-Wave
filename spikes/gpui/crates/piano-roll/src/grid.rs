//! Canvas painting for the note grid and the velocity lane: plain quads, one per cell or note.

use gpui::{fill, point, px, quad, rgb, size, BorderStyle, Bounds, Pixels, Window};
use prowave_gpui_kit::theme::*;

use crate::model::{is_black, Note, BAR_TICKS, PPQ};

#[derive(Clone)]
pub struct View {
    pub notes: Vec<Note>,
    pub selected: Vec<u32>,
    pub scroll_tick: f32,
    pub top_pitch: u8,
    pub px_per_tick: f32,
    pub row_h: f32,
    pub playhead: f32,
    pub snap: u32,
    pub length_ticks: u32,
}

fn f(p: Pixels) -> f32 {
    f32::from(p)
}

fn r(x: f32, y: f32, w: f32, h: f32) -> Bounds<Pixels> {
    Bounds {
        origin: point(px(x), px(y)),
        size: size(px(w), px(h)),
    }
}

fn shade(vel: u8) -> u32 {
    let k = 0.5 + 0.5 * vel as f32 / 127.0;
    let c = |v: u32| (v as f32 * k) as u32;
    (c(0x3c) << 16) | (c(0xb9) << 8) | c(0x46)
}

impl View {
    pub fn x_of(&self, tick: u32) -> f32 {
        (tick as f32 - self.scroll_tick) * self.px_per_tick
    }

    pub fn rows(&self, height: f32) -> usize {
        (height / self.row_h).ceil() as usize + 1
    }

    pub fn paint_grid(&self, b: Bounds<Pixels>, window: &mut Window) {
        let (ox, oy, w, h) = (
            f(b.origin.x),
            f(b.origin.y),
            f(b.size.width),
            f(b.size.height),
        );
        for row in 0..self.rows(h) {
            let Some(pitch) = self.top_pitch.checked_sub(row as u8) else {
                break;
            };
            let y = oy + row as f32 * self.row_h;
            let color = if is_black(pitch) {
                ROW_BLACK
            } else {
                ROW_WHITE
            };
            window.paint_quad(fill(r(ox, y, w, self.row_h), rgb(color)));
            let line = if pitch % 12 == 0 {
                0x3a_3a3a
            } else {
                0x24_2424
            };
            window.paint_quad(fill(r(ox, y + self.row_h - 1.0, w, 1.0), rgb(line)));
        }
        let end_x = self.x_of(self.length_ticks).min(w);
        let first = (self.scroll_tick.max(0.0) as u32) / self.snap * self.snap;
        let last = (self.scroll_tick + w / self.px_per_tick) as u32 + self.snap;
        let mut t = first;
        while t <= last.min(self.length_ticks) {
            let x = self.x_of(t);
            let step_px = self.snap as f32 * self.px_per_tick;
            let (col, show) = if t.is_multiple_of(BAR_TICKS) {
                (0x58_5858, true)
            } else if t.is_multiple_of(PPQ) {
                (0x3a_3a3a, true)
            } else {
                (0x2a_2a2a, step_px >= 8.0)
            };
            if show && x >= 0.0 && x <= w {
                window.paint_quad(fill(r(ox + x, oy, 1.0, h), rgb(col)));
            }
            t += self.snap;
        }
        window.paint_quad(fill(
            r(ox + end_x, oy, (w - end_x).max(0.0), h),
            gpui::rgba(0x0000_0070),
        ));
        for n in &self.notes {
            let Some(row) = self.top_pitch.checked_sub(n.pitch) else {
                continue;
            };
            let x = self.x_of(n.start);
            let nw = n.len as f32 * self.px_per_tick;
            if x + nw < 0.0 || x > w || row as f32 * self.row_h > h {
                continue;
            }
            let sel = self.selected.contains(&n.id);
            let color = if sel { NOTE_SEL } else { shade(n.vel) };
            window.paint_quad(quad(
                r(
                    ox + x,
                    oy + row as f32 * self.row_h + 1.0,
                    (nw - 1.0).max(2.0),
                    self.row_h - 2.0,
                ),
                px(2.),
                rgb(color),
                px(1.),
                rgb(0x14_1414),
                BorderStyle::Solid,
            ));
        }
        let px_x = self.x_of(self.playhead as u32);
        if (0.0..=w).contains(&px_x) {
            window.paint_quad(fill(r(ox + px_x, oy, 1.5, h), rgb(0xf0_f0f0)));
        }
    }

    pub fn paint_velocity(&self, b: Bounds<Pixels>, window: &mut Window) {
        let (ox, oy, w, h) = (
            f(b.origin.x),
            f(b.origin.y),
            f(b.size.width),
            f(b.size.height),
        );
        window.paint_quad(fill(b, rgb(0x20_2020)));
        for t in (0..=self.length_ticks).step_by(PPQ as usize) {
            let x = self.x_of(t);
            if (0.0..=w).contains(&x) {
                let col = if t.is_multiple_of(BAR_TICKS) {
                    0x44_4444
                } else {
                    0x2a_2a2a
                };
                window.paint_quad(fill(r(ox + x, oy, 1.0, h), rgb(col)));
            }
        }
        for n in &self.notes {
            let x = self.x_of(n.start);
            if !(0.0..=w).contains(&x) {
                continue;
            }
            let bar = n.vel as f32 / 127.0 * (h - 8.0);
            let col = if self.selected.contains(&n.id) {
                NOTE_SEL
            } else {
                NOTE_GREEN
            };
            window.paint_quad(fill(r(ox + x, oy + h - bar, 2.0, bar), rgb(col)));
            window.paint_quad(quad(
                r(ox + x - 2.0, oy + h - bar - 3.0, 6.0, 6.0),
                px(3.),
                rgb(col),
                px(0.),
                rgb(col),
                BorderStyle::Solid,
            ));
        }
    }
}
