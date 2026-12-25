//! Painting the roll: the ruler and the region's strip, the keys, the grid with its notes, the
//! lane under them and the Time Handles. Only what is in view is painted.

use prowave_document::i18n::tr;
use prowave_studio::piano_handles::{self, Part};
use prowave_studio::piano_lane::{self, Axis, LaneParam};
use prowave_studio::piano_roll::content::{self, c_label, is_black, Region, Shown};
use prowave_studio::piano_roll::{piano_step, Areas, Drag, Geo, PianoView};
use prowave_studio::session::Session;
use prowave_ui_kit::Theme;

use super::super::canvas::{alpha, colour, Area, Canvas, BLACK, WHITE};
use super::{shown, view_of, Surface};
use crate::shell::Shell;

/// The studio's rectangle as the canvas's.
fn area(a: prowave_studio::piano_roll::Area) -> Area {
    Area::new(a.x, a.y, a.w, a.h)
}

/// `a` blended towards `b` by `t`.
fn mix(a: gpui::Rgba, b: gpui::Rgba, t: f32) -> gpui::Rgba {
    let at = |a: f32, b: f32| a + (b - a) * t;
    gpui::Rgba {
        r: at(a.r, b.r),
        g: at(a.g, b.g),
        b: at(a.b, b.b),
        a: 1.0,
    }
}

/// What one frame of the roll is painted from.
struct Scene<'a> {
    session: &'a Session,
    theme: Theme,
    areas: Areas,
    geo: Geo,
    view: &'a PianoView,
    info: Region,
    at: (usize, usize),
    /// Where the pointer of a drag is, for the rubber band.
    pointer: Option<(f32, f32)>,
}

pub(super) fn roll(
    c: &mut Canvas,
    shell: &mut Shell,
    surface: Surface,
    areas: &Areas,
    theme: Theme,
) {
    let Shown::Notes(t, r) = shown(&shell.session.project, &shell.session.ui, surface) else {
        return;
    };
    // The preview of the MIDI FX keeps what it made of the region until the song changes.
    let fx = shell.piano_fx(surface, (t, r));
    let pointer = shell.piano.gesture_pointer(surface);
    let readout = shell
        .piano
        .readout
        .filter(|(at, _, _)| *at == surface)
        .map(|(_, at, value)| (at, value));
    let session = &shell.session;
    let (p, s) = (&session.project, &session.ui);
    let view = view_of(s, surface);
    let info = content::Region::new(p, (t, r));
    let step = piano_step(
        s.tracks.snap,
        view.beat_px,
        info.beats_per_bar,
        info.beat_unit,
    );
    let scene = Scene {
        session,
        theme,
        areas: *areas,
        geo: Geo::new(areas.grid, view, step),
        view,
        info,
        at: (t, r),
        pointer,
    };
    scene.paint(c, &fx, readout);
}

impl Scene<'_> {
    fn paint(&self, c: &mut Canvas, fx: &[(f32, f32, u8)], readout: Option<((f32, f32), u8)>) {
        let a = &self.areas;
        c.rect(area(a.editor), self.theme.mixer_bg);
        let bars = self.bars();
        self.grid(c, &bars);
        c.clip(area(a.grid), |c| {
            self.notes(c);
            self.fx(c, fx);
            self.marquee(c);
        });
        self.keys(c);
        self.lane(c, &bars);
        self.ruler(c, &bars);
        self.playhead(c);
        self.handles(c);
        for track in [a.hbar, a.vbar] {
            c.rect(area(track), self.theme.roll_ruler);
        }
        if let Some(((x, y), value)) = readout {
            let text = value.to_string();
            let w = c.width_of(&text, 11.0) + 10.0;
            let box_ = Area::new(x + 12.0, y - 22.0, w, 16.0);
            c.round(box_, 3.0, self.theme.drag_label);
            c.text(box_.x + 5.0, box_.y + 8.0, 11.0, self.theme.text, &text);
        }
    }

    /// The bar lines in view, as (beats from the region's start, 0-based bar).
    fn bars(&self) -> Vec<(f64, u32)> {
        let (v, grid) = (self.view, self.areas.grid);
        let from = v.scroll_x / v.beat_px;
        let to = (v.scroll_x + grid.w) / v.beat_px;
        self.info.bar_starts(&self.session.project, from, to)
    }

    fn grid(&self, c: &mut Canvas, bars: &[(f64, u32)]) {
        let (t, geo) = (&self.theme, &self.geo);
        let grid = area(self.areas.grid);
        c.clip(grid, |c| {
            let (low, high) = geo.pitches();
            for pitch in low..=high {
                let y = geo.y_of(pitch);
                let row = Area::new(grid.x, y, grid.w, geo.key_h);
                let back = if is_black(pitch) {
                    t.roll_black
                } else {
                    t.roll_white
                };
                c.rect(row, back);
                if pitch % 12 == 0 {
                    c.rect(
                        Area::new(grid.x, row.bottom() - 1.0, grid.w, 1.0),
                        t.roll_octave,
                    );
                }
            }
            let line = |c: &mut Canvas, x: f32, color| {
                c.rect(Area::new(x.floor(), grid.y, 1.0, grid.h), color);
            };
            let first = (geo.scroll_x / geo.beat_px).floor() as i32;
            let last = ((geo.scroll_x + grid.w) / geo.beat_px).ceil() as i32;
            let step = geo.step;
            let divide = (step < 1.0 && step * geo.beat_px >= 8.0).then_some(step);
            for beat in first..=last {
                line(c, geo.x_of(beat as f32), t.roll_beat);
                if let Some(step) = divide {
                    let mut k = step;
                    while k < 1.0 {
                        line(c, geo.x_of(beat as f32 + k), t.roll_sub);
                        k += step;
                    }
                }
            }
            for &(rel, _) in bars {
                line(c, geo.x_of(rel as f32), t.roll_bar);
            }
            // Outside the region: dim.
            let (x0, x1) = (geo.x_of(0.0), geo.x_of(self.info.len_beats));
            let shade = alpha(BLACK, 0.35);
            if x0 > grid.x {
                let w = x0.min(grid.right()) - grid.x;
                c.rect(Area::new(grid.x, grid.y, w, grid.h), shade);
            }
            if x1 < grid.right() {
                let x = x1.max(grid.x);
                c.rect(Area::new(x, grid.y, grid.right() - x, grid.h), shade);
            }
        });
    }

    fn notes(&self, c: &mut Canvas) {
        let (t, r) = self.at;
        let notes = &self.session.project.tracks[t].regions[r].notes;
        // A lookup, not a search of the selection for each of thousands of notes.
        let mut selected = vec![false; notes.len()];
        for &i in &self.session.ui.piano.selected {
            if let Some(s) = selected.get_mut(i) {
                *s = true;
            }
        }
        let region = self.info.color;
        let color_by = self.view.extras.color;
        let dark = self.theme.roll_black;
        for (i, n) in notes.iter().enumerate() {
            let bar = self.geo.note(n);
            if !self.geo.shows(&bar) {
                continue;
            }
            let base = colour(color_by.of(n, region));
            let (fill, edge, ink) = if selected[i] {
                let fill = self.theme.note_selected;
                (fill, mix(base, dark, 0.3), mix(base, dark, 0.45))
            } else {
                (base, mix(base, dark, 0.6), mix(base, WHITE, 0.65))
            };
            let a = area(bar);
            c.framed(a, 1.5, fill, edge);
            // Logic draws each note's velocity as a line along it; a short note has no room.
            let w = (a.w - 5.0) * f32::from(n.vel.min(127)) / 127.0;
            if a.w >= 10.0 && w > 1.0 && a.h >= 6.0 {
                let y = (a.y + a.h / 2.0 - 0.75).floor();
                c.rect(Area::new(a.x + 2.5, y, w, 1.5), ink);
            }
        }
    }

    /// What the MIDI FX make of the region, outlined over it.
    fn fx(&self, c: &mut Canvas, fx: &[(f32, f32, u8)]) {
        for &(start, len, pitch) in fx {
            let bar = self.geo.bar_of(start, len, i32::from(pitch));
            if !self.geo.shows(&bar) {
                continue;
            }
            c.round(area(bar), 1.5, alpha(WHITE, 0.07));
            c.outline(area(bar), 1.5, 1.0, alpha(WHITE, 0.65));
        }
    }

    fn marquee(&self, c: &mut Canvas) {
        let Drag::Marquee { from } = &self.view.drag else {
            return;
        };
        let Some((x, y)) = self.pointer else {
            return;
        };
        let band = Area::new(
            from[0].min(x),
            from[1].min(y),
            (from[0] - x).abs(),
            (from[1] - y).abs(),
        );
        c.rect(band, alpha(WHITE, 0.09));
        c.outline(band, 0.0, 1.0, alpha(WHITE, 0.6));
    }

    fn keys(&self, c: &mut Canvas) {
        let (t, geo) = (&self.theme, &self.geo);
        let keys = area(self.areas.keys);
        let held = self.view.held.map(i32::from);
        c.clip(keys, |c| {
            c.rect(keys, t.key_white);
            let (low, high) = geo.pitches();
            let (black_w, half) = (keys.w * 0.6, geo.key_h / 2.0);
            // The white keys meet in the middle of each black row and at the B/C and E/F
            // edges.
            let white_span = |pitch: i32| {
                let top = geo.y_of(pitch);
                let above = if pitch < 127 && is_black(pitch + 1) {
                    half
                } else {
                    0.0
                };
                let below = if pitch > 0 && is_black(pitch - 1) {
                    half
                } else {
                    0.0
                };
                (top - above, top + geo.key_h + below)
            };
            for pitch in (low - 1).max(0)..=(high + 1).min(127) {
                if is_black(pitch) {
                    continue;
                }
                let (top, bottom) = white_span(pitch);
                if held == Some(pitch) {
                    c.rect(Area::new(keys.x, top, keys.w, bottom - top), t.key_held);
                }
                c.rect(Area::new(keys.x, bottom - 1.0, keys.w, 1.0), t.key_line);
            }
            for pitch in low..=high {
                let y = geo.y_of(pitch);
                if is_black(pitch) {
                    let key = Area::new(keys.x, y, black_w, geo.key_h);
                    let face = if held == Some(pitch) {
                        t.key_held
                    } else {
                        t.key_black
                    };
                    c.corners(key, [0.0, 2.0, 2.0, 0.0], face);
                } else if pitch % 12 == 0 && geo.key_h >= 8.0 {
                    let size = (geo.key_h - 2.0).min(10.0);
                    let ink = t.key_black;
                    c.text_right(keys.right() - 3.0, y + half, size, ink, &c_label(pitch));
                }
            }
            c.rect(Area::new(keys.right() - 1.0, keys.y, 1.0, keys.h), t.split);
        });
    }

    fn ruler(&self, c: &mut Canvas, bars: &[(f64, u32)]) {
        let (t, geo, info) = (&self.theme, &self.geo, &self.info);
        let (a, ruler, strip) = (&self.areas, area(self.areas.ruler), area(self.areas.strip));
        // Over the keys too, where Logic has a blank corner.
        let corner = Area::new(a.keys.x, a.editor.y, a.keys.w, a.grid.y - a.editor.y);
        c.rect(corner, t.roll_ruler);
        c.rect(ruler, t.roll_ruler);
        let half_bar = info.beats_per_bar as f32 / 2.0 * geo.beat_px;
        c.clip(ruler, |c| {
            for &(rel, bar0) in bars {
                let x = geo.x_of(rel as f32).floor();
                c.rect(
                    Area::new(x, ruler.y + 3.0, 1.0, ruler.h - 3.0),
                    t.ruler_tick,
                );
                if info.labels_bar(bar0, geo.beat_px) {
                    let text = format!("{}", bar0 + 1);
                    c.text(x + 3.0, ruler.y + ruler.h / 2.0, 11.0, t.ruler_text, &text);
                }
                // Logic numbers the middle of a wide bar too.
                if half_bar >= 60.0 {
                    let mid = rel + info.beats_per_bar / 2.0;
                    let x = geo.x_of(mid as f32).floor();
                    c.rect(Area::new(x, ruler.bottom() - 6.0, 1.0, 6.0), t.ruler_tick);
                    let beat = (info.beats_per_bar / 2.0 / info.beat_unit).round() as u32;
                    let text = format!("{}.{}", bar0 + 1, beat + 1);
                    c.text(x + 3.0, ruler.y + ruler.h / 2.0, 10.0, t.text_dim, &text);
                }
            }
            c.rect(
                Area::new(ruler.x, ruler.bottom() - 1.0, ruler.w, 1.0),
                t.split,
            );
        });
        c.clip(strip, |c| {
            c.rect(strip, t.roll_ruler);
            let (x0, x1) = (
                geo.x_of(0.0).max(strip.x),
                geo.x_of(info.len_beats).min(strip.right()),
            );
            if x1 > x0 {
                let color = colour(info.color);
                let face = Area::new(x0, strip.y + 1.0, x1 - x0, strip.h - 1.0);
                c.rect(face, mix(color, WHITE, 0.55));
                // Ticks on the beats, as Logic marks the region's strip.
                if geo.beat_px >= 8.0 {
                    let first = (geo.scroll_x / geo.beat_px).floor().max(0.0) as i32;
                    let last = ((geo.scroll_x + strip.w) / geo.beat_px).ceil() as i32;
                    for beat in first..=last {
                        let x = geo.x_of(beat as f32).floor();
                        if x > x0 && x < x1 {
                            let tick = Area::new(x, face.bottom() - 6.0, 1.0, 6.0);
                            c.rect(tick, mix(color, BLACK, 0.2));
                        }
                    }
                }
                let ink = mix(color, BLACK, 0.7);
                let name = format!("▸ {}", info.name);
                c.text(x0 + 6.0, strip.y + strip.h / 2.0, 11.0, ink, &name);
            }
            c.rect(
                Area::new(strip.x, strip.bottom() - 1.0, strip.w, 1.0),
                t.split,
            );
        });
    }

    fn lane(&self, c: &mut Canvas, bars: &[(f64, u32)]) {
        let t = &self.theme;
        let (lane, label) = (area(self.areas.lane), area(self.areas.lane_label));
        let (ti, ri) = self.at;
        let region = &self.session.project.tracks[ti].regions[ri];
        let param = self.view.lane.param;
        let axis = Axis {
            left: self.areas.lane.x,
            beat_px: self.view.beat_px,
            scroll_x: self.view.scroll_x,
        };
        c.rect(label, t.toolbar);
        let mut title = match param {
            LaneParam::Velocity => tr("Velocity").to_string(),
            _ => piano_lane::name(param),
        };
        c.clip(label, |c| {
            // As large as fits the narrow column left of the lane; a controller whose name
            // does not fit goes by its number.
            let room = label.w - 3.0;
            if let LaneParam::Control(n @ 0..=127) = param {
                if c.width_of(&title, 8.0) > room {
                    title = format!("CC {n}");
                }
            }
            let size = (10.0 * room / c.width_of(&title, 10.0)).clamp(7.0, 10.0);
            let w = c.width_of(&title, size).min(room);
            let x = label.x + (label.w - w) / 2.0;
            c.text(x, label.y + label.h / 2.0 - 6.0, size, t.text_dim, &title);
            let (cx, cy) = (label.x + label.w / 2.0, label.y + label.h / 2.0 + 8.0);
            c.polygon(
                &[(cx - 4.0, cy - 2.0), (cx + 4.0, cy - 2.0), (cx, cy + 3.0)],
                t.text_dim,
            );
        });
        let top = Area::new(self.areas.editor.x, lane.y - 1.0, self.areas.editor.w, 1.0);
        c.rect(top, t.split);
        c.clip(lane, |c| {
            c.rect(lane, t.roll_white);
            for f in [0.25f32, 0.5, 0.75] {
                let y = (lane.bottom() - f * lane.h).floor();
                c.rect(Area::new(lane.x, y, lane.w, 1.0), t.roll_beat);
            }
            for &(rel, _) in bars {
                let x = axis.x(rel as f32).floor();
                c.rect(Area::new(x, lane.y, 1.0, lane.h), t.roll_bar);
            }
            match param {
                LaneParam::Velocity => self.velocities(c, axis, &region.notes),
                LaneParam::Control(num) => self.controls(c, axis, num, &region.controls),
            }
        });
    }

    fn velocities(&self, c: &mut Canvas, axis: Axis, notes: &[prowave_document::model::Note]) {
        let lane = self.areas.lane;
        let chosen = &self.session.ui.piano.selected;
        let mut selected = vec![false; notes.len()];
        for &i in chosen {
            if let Some(s) = selected.get_mut(i) {
                *s = true;
            }
        }
        for (i, n) in notes.iter().enumerate() {
            let x = axis.x(n.start);
            if x < lane.x - 4.0 || x > lane.right() + 4.0 {
                continue;
            }
            let top = piano_lane::y_of(lane, u16::from(n.vel), 127);
            let (line, dot) = if selected[i] {
                (WHITE, WHITE)
            } else {
                (self.theme.lane_line, self.theme.lane_dot)
            };
            // Logic shows each note's velocity as a dot with a line along the note.
            let end = axis.x(n.start + n.len);
            if end - x >= 6.0 {
                c.rect(Area::new(x, top - 0.75, end - x, 1.5), line);
            }
            c.round(Area::new(x - 2.5, top - 2.5, 5.0, 5.0), 2.5, dot);
        }
    }

    fn controls(
        &self,
        c: &mut Canvas,
        axis: Axis,
        num: u8,
        controls: &[prowave_document::model::Control],
    ) {
        use prowave_document::model::PITCH_BEND;
        let lane = self.areas.lane;
        let most = prowave_document::piano_ops::most(num);
        // Pitch bend is drawn from its centre.
        let from = if num == PITCH_BEND { 8192 } else { 0 };
        let zero = piano_lane::y_of(lane, from, most);
        let mut events: Vec<_> = controls
            .iter()
            .filter(|c| c.num == num && c.chan == 0)
            .collect();
        events.sort_by(|a, b| a.start.total_cmp(&b.start));
        let fill = alpha(self.theme.lane_line, 0.25);
        for (k, e) in events.iter().enumerate() {
            let x = axis.x(e.start);
            let next = events.get(k + 1).map_or(lane.right(), |n| axis.x(n.start));
            if next < lane.x || x > lane.right() {
                continue;
            }
            let y = piano_lane::y_of(lane, e.val, most);
            let held = Area::new(x, y.min(zero), next - x, (zero - y).abs());
            c.rect(held, fill);
            c.rect(Area::new(x, y - 0.75, next - x, 1.5), self.theme.lane_line);
            c.round(
                Area::new(x - 2.0, y - 2.0, 4.0, 4.0),
                2.0,
                self.theme.lane_dot,
            );
        }
    }

    /// The playhead's line over the grid and its head in the ruler, in the colour of the
    /// Tracks area's, red while recording.
    fn playhead(&self, c: &mut Canvas) {
        let grid = self.areas.grid;
        let x = self.geo.x_of(self.info.position as f32);
        if x < grid.x || x > grid.right() {
            return;
        }
        let color = if self.session.project.recording {
            self.theme.record
        } else {
            self.theme.playhead
        };
        c.rect(Area::new(x, grid.y, 1.0, grid.h), color);
        let top = self.areas.ruler.y + 2.0;
        c.polygon(&[(x - 5.0, top), (x + 5.0, top), (x, top + 8.0)], color);
    }

    /// The Time Handles over the region's strip.
    fn handles(&self, c: &mut Canvas) {
        let chosen = &self.session.ui.piano.selected;
        if !self.view.extras.show_handles || chosen.len() < 2 {
            return;
        }
        let (t, r) = self.at;
        let notes = &self.session.project.tracks[t].regions[r].notes;
        let Some((t0, t1)) = piano_handles::span(notes, chosen) else {
            return;
        };
        let strip = self.areas.strip;
        let ends = (self.geo.x_of(t0), self.geo.x_of(t1));
        let orange = self.theme.note_handle;
        c.clip(area(strip), |c| {
            let body = piano_handles::part_area(strip, ends, Part::Body);
            c.rect(area(body), alpha(orange, 0.45));
            for part in [Part::Start, Part::End] {
                let a = area(piano_handles::part_area(strip, ends, part));
                c.round(a, 2.0, orange);
                c.outline(a, 2.0, 1.0, BLACK);
            }
        });
    }
}
