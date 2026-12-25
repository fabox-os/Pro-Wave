//! Plumbline's middle graph: what is heard and what is made, with the correction behind.

use prowave_studio::plumbline_ui::{note_text, voice_range, Ring, BARS, HISTORY, SPAN_SEMITONES};
use prowave_ui_kit::hex;

use super::super::super::face::Face;
use super::super::stage::{disc, tint};
use super::{CYAN, GOLD, GOLD_DIM, GRID, PANEL, SOFT, TEXT, WELL, YELLOW};
use crate::shell::canvas::{Area, Canvas};

/// What the graph paints from.
pub(super) struct Picture {
    ring: Ring,
    range: (f32, f32),
}

impl Picture {
    pub fn of(face: &Face) -> Self {
        Self {
            ring: face.memory.pitch.clone().unwrap_or_default(),
            range: voice_range(&face.values.insert.params),
        }
    }

    pub fn paint(&self, c: &mut Canvas) {
        let outer = GRID.span(462.0, 142.0, 1323.0, 626.0);
        c.framed(outer, 8.0, hex(PANEL), hex(GOLD_DIM));
        disc(c, GRID.at(492.0, 178.0), 4.4, hex(CYAN));
        c.text(
            GRID.x(513.0),
            GRID.y(178.0),
            9.6,
            hex(TEXT),
            "PITCH SPECTRUM & CORRECTION MATRIX",
        );
        let well = GRID.span(487.0, 210.0, 1299.0, 560.0);
        c.framed(well, 4.0, hex(WELL), hex(GOLD_DIM));
        self.curves(c, well.shrunk(4.0, 6.0));
        self.readout(c);
        self.legend(c);
    }

    /// The bars of the correction, the two curves and the newest reading. A pitch is drawn as
    /// its distance from the note aimed at (up is sharp), so the corrected pitch lies along the
    /// middle line and the singing moves about it.
    fn curves(&self, c: &mut Canvas, inner: Area) {
        let width = inner.w / BARS as f32;
        for (b, level) in self.ring.correction_bars().into_iter().enumerate() {
            let height = inner.h * 0.7 * level;
            if height <= 0.0 {
                continue;
            }
            let x = inner.x + width * b as f32;
            let top = inner.bottom() - height;
            let bar = [
                (x, top),
                (x + width - 1.0, top),
                (x + width - 1.0, inner.bottom()),
                (x, inner.bottom()),
            ];
            c.shaded(&bar, tint(0x00e5ff, 38), tint(0x0e141e, 50));
        }
        let middle = inner.y + inner.h / 2.0;
        c.rect(Area::new(inner.x, middle, inner.w, 0.8), tint(0xffffff, 28));
        let at = |slot: usize, deviation: f32| {
            let x = inner.x + inner.w * (slot as f32 + 0.5) / HISTORY as f32;
            let part = (deviation / SPAN_SEMITONES).clamp(-1.0, 1.0);
            (x, middle - part * (inner.h / 2.0 - 2.0))
        };
        for (col, rgb, width, glow) in [(0, 0xd4af37, 2.2, false), (1, 0x00e5ff, 2.6, true)] {
            for run in self.ring.curve(col) {
                let points: Vec<(f32, f32)> =
                    run.into_iter().map(|(slot, d)| at(slot, d)).collect();
                if glow {
                    c.line(&points, width * 3.2, tint(rgb, 40));
                    c.line(&points, width * 1.9, tint(rgb, 70));
                }
                c.line(&points, width, hex(rgb));
            }
        }
        if let Some((slot, d)) = self.ring.node() {
            let point = at(slot, d);
            disc(c, point, 7.0, tint(0xffffff, 34));
            disc(c, point, 3.6, hex(0xffffff));
        }
    }

    /// The note aimed at and how far the singing is from it, in the graph's corner.
    fn readout(&self, c: &mut Canvas) {
        let (target, deviation) = self.ring.target();
        let y = GRID.y(236.0);
        let mut x = GRID.x(505.0);
        x += c.text(x, y, 8.0, hex(SOFT), "TARGET:") + 6.0;
        x += c.text(x, y, 9.0, hex(GOLD), &target) + 18.0;
        x += c.text(x, y, 8.0, hex(SOFT), "DEV.") + 6.0;
        c.text(x, y, 9.0, hex(CYAN), &deviation);
    }

    /// The range of the voice and what the two colours are.
    fn legend(&self, c: &mut Canvas) {
        let y = GRID.y(590.0);
        let low = format!("MIN: {}", note_text(self.range.0));
        c.text(GRID.x(487.0), y, 8.0, hex(SOFT), &low);
        let high = format!("MAX: {}", note_text(self.range.1));
        c.text_right(GRID.x(1299.0), y, 8.0, hex(SOFT), &high);
        for (x, rgb, name) in [
            (722.0, YELLOW, "INPUT NOTE"),
            (884.0, CYAN, "CORRECTED PITCH"),
        ] {
            disc(c, GRID.at(x, 591.0), 4.0, hex(rgb));
            c.text(GRID.x(x + 15.0), y, 8.0, hex(SOFT), name);
        }
    }
}
