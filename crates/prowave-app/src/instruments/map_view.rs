//! The zone map (Logic: the Zone view of Sampler): keys across, velocities up. A zone is
//! picked with a press; dragging its middle moves it, dragging an edge changes that limit.
//! Below it is a keyboard that plays the instrument.

use egui::{pos2, vec2, Color32, Pos2, Rect, Sense, Stroke, StrokeKind, Ui};

use super::common::hold_key;
use super::mapping::{Mapping, ZoneDef};
use crate::drum_machine_ui::key_name;
use crate::UiState;

const KEY_W: f32 = 6.0;
const MAP_H: f32 = 160.0;
const KEYBOARD_H: f32 = 34.0;
/// How close, in points, a press has to be to an edge to drag it.
const EDGE: f32 = 4.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Middle,
    LowKey,
    HighKey,
    HighVelocity,
    LowVelocity,
}

/// A zone being dragged.
#[derive(Clone, Copy, Debug)]
pub struct Drag {
    zone: usize,
    part: Part,
    from: (i32, i32),
    /// The zone's low and high key, low and high velocity and root key when the drag began.
    was: [u8; 5],
}

/// Where keys and velocities are on screen.
struct Axis(Rect);

impl Axis {
    fn x(&self, key: u8) -> f32 {
        self.0.left() + f32::from(key) * KEY_W
    }

    fn y(&self, velocity: u8) -> f32 {
        self.0.bottom() - f32::from(velocity) / 128.0 * self.0.height()
    }

    fn zone(&self, z: &ZoneDef) -> Rect {
        Rect::from_min_max(
            pos2(self.x(z.key_low), self.y(z.vel_high.saturating_add(1))),
            pos2(self.x(z.key_high.saturating_add(1)), self.y(z.vel_low)),
        )
    }

    fn at(&self, p: Pos2) -> (i32, i32) {
        let key = ((p.x - self.0.left()) / KEY_W).floor() as i32;
        let velocity = ((self.0.bottom() - p.y) / self.0.height() * 128.0).floor() as i32;
        (key.clamp(0, 127), velocity.clamp(0, 127))
    }
}

/// Which part of a zone drawn in `r` a press at `p` takes hold of.
pub fn part_at(r: Rect, p: Pos2) -> Part {
    let wide = r.width() > 3.0 * EDGE;
    let tall = r.height() > 3.0 * EDGE;
    if wide && p.x - r.left() < EDGE {
        Part::LowKey
    } else if wide && r.right() - p.x < EDGE {
        Part::HighKey
    } else if tall && p.y - r.top() < EDGE {
        Part::HighVelocity
    } else if tall && r.bottom() - p.y < EDGE {
        Part::LowVelocity
    } else {
        Part::Middle
    }
}

/// Moves the dragged zone to follow the pointer at key and velocity `to`.
pub fn apply(z: &mut ZoneDef, drag: &Drag, to: (i32, i32)) {
    let [low, high, soft, loud, root] = drag.was.map(i32::from);
    let (dk, dv) = (to.0 - drag.from.0, to.1 - drag.from.1);
    let key = |k: i32| k.clamp(0, 127) as u8;
    match drag.part {
        Part::Middle => {
            // The whole zone, with its root, stays on the keyboard and in range.
            let dk = dk.clamp(-low, 127 - high);
            let dv = dv.clamp(-soft, 127 - loud);
            (z.key_low, z.key_high) = (key(low + dk), key(high + dk));
            z.root_key = key(root + dk);
            (z.vel_low, z.vel_high) = (key(soft + dv), key(loud + dv));
        }
        Part::LowKey => z.key_low = key((low + dk).min(high)),
        Part::HighKey => z.key_high = key((high + dk).max(low)),
        Part::HighVelocity => z.vel_high = key((loud + dv).max(soft)),
        Part::LowVelocity => z.vel_low = key((soft + dv).min(loud)),
    }
}

/// Draws the map of `mapping`, the zones of group `group` bright, and edits the zone picked.
pub fn show(
    ui: &mut Ui,
    mapping: &mut Mapping,
    group: usize,
    zone: &mut Option<usize>,
    drag: &mut Option<Drag>,
) {
    let (rect, response) =
        ui.allocate_exact_size(vec2(128.0 * KEY_W, MAP_H), Sense::click_and_drag());
    let axis = Axis(rect);
    let pressed = response.is_pointer_button_down_on() && ui.input(|i| i.pointer.primary_pressed());
    if let Some(pos) = response.interact_pointer_pos() {
        if pressed {
            // The picked zone first, then the group's, then any.
            let hit = |i: &usize| axis.zone(&mapping.zones[*i]).contains(pos);
            let in_group = |i: &usize| mapping.zones[*i].group == group;
            let all = 0..mapping.zones.len();
            let found = zone
                .filter(|i| *i < mapping.zones.len() && hit(i))
                .or_else(|| all.clone().rev().find(|i| hit(i) && in_group(i)))
                .or_else(|| all.clone().rev().find(hit));
            *zone = found;
            *drag = found.map(|i| {
                let z = &mapping.zones[i];
                Drag {
                    zone: i,
                    part: part_at(axis.zone(z), pos),
                    from: axis.at(pos),
                    was: [z.key_low, z.key_high, z.vel_low, z.vel_high, z.root_key],
                }
            });
        }
        if response.dragged() {
            if let Some(d) = drag {
                if let Some(z) = mapping.zones.get_mut(d.zone) {
                    apply(z, d, axis.at(pos));
                }
            }
        }
    }
    if !ui.input(|i| i.pointer.primary_down()) {
        *drag = None;
    }
    let g = ui.painter_at(rect);
    g.rect_filled(rect, 2.0, Color32::from_rgb(0x1c, 0x1f, 0x24));
    for octave in (0..128).step_by(12) {
        g.vline(
            axis.x(octave),
            rect.y_range(),
            Stroke::new(1.0, Color32::from_gray(0x33)),
        );
        g.text(
            pos2(axis.x(octave) + 2.0, rect.top() + 2.0),
            egui::Align2::LEFT_TOP,
            key_name(octave),
            egui::FontId::proportional(9.0),
            Color32::from_gray(0x77),
        );
    }
    for (i, z) in mapping.zones.iter().enumerate() {
        let r = axis.zone(z);
        let picked = *zone == Some(i);
        let fill = if picked {
            Color32::from_rgba_unmultiplied(0xff, 0x9f, 0x40, 110)
        } else if z.group == group {
            Color32::from_rgba_unmultiplied(0x5b, 0x8d, 0xd9, 90)
        } else {
            Color32::from_rgba_unmultiplied(0x80, 0x80, 0x80, 40)
        };
        g.rect_filled(r, 2.0, fill);
        g.rect_stroke(
            r,
            2.0,
            Stroke::new(1.0, Color32::from_gray(0xc0)),
            StrokeKind::Inside,
        );
        // The root key.
        g.vline(
            axis.x(z.root_key) + KEY_W / 2.0,
            r.y_range(),
            Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 60)),
        );
    }
}

/// Whether `key` is a black one.
fn black(key: u8) -> bool {
    matches!(key % 12, 1 | 3 | 6 | 8 | 10)
}

/// The keyboard under the map: pressing a key plays it on track `track`.
pub fn keyboard(ui: &mut Ui, s: &mut UiState, track: usize) {
    let (rect, response) = ui.allocate_exact_size(vec2(128.0 * KEY_W, KEYBOARD_H), Sense::drag());
    let g = ui.painter_at(rect);
    for key in 0..128u8 {
        let r = Rect::from_min_size(
            pos2(rect.left() + f32::from(key) * KEY_W, rect.top()),
            vec2(KEY_W, KEYBOARD_H),
        );
        let color = if s.instruments.held == Some(key) {
            Color32::from_rgb(0x5b, 0x8d, 0xd9)
        } else if black(key) {
            Color32::from_gray(0x22)
        } else {
            Color32::from_gray(0xe0)
        };
        g.rect_filled(r.shrink2(vec2(0.5, 0.0)), 1.0, color);
    }
    if response.is_pointer_button_down_on() {
        if let Some(pos) = response.interact_pointer_pos() {
            let key = ((pos.x - rect.left()) / KEY_W).floor().clamp(0.0, 127.0) as u8;
            hold_key(s, track, key, 100);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dragging_moves_a_zone_or_one_of_its_limits() {
        let mut z = ZoneDef::new("/a.wav");
        (z.key_low, z.key_high, z.root_key) = (60, 71, 64);
        (z.vel_low, z.vel_high) = (10, 100);
        let start = z.clone();
        let drag = |part| Drag {
            zone: 0,
            part,
            from: (65, 50),
            was: [60, 71, 10, 100, 64],
        };
        apply(&mut z, &drag(Part::Middle), (77, 60));
        assert_eq!(
            (z.key_low, z.key_high, z.root_key, z.vel_low, z.vel_high),
            (72, 83, 76, 20, 110)
        );
        // It stops at the edges, keeping its size.
        apply(&mut z, &drag(Part::Middle), (500, -500));
        assert_eq!(
            (z.key_low, z.key_high, z.vel_low, z.vel_high),
            (116, 127, 0, 90)
        );
        let mut z = start.clone();
        apply(&mut z, &drag(Part::LowKey), (100, 50));
        assert_eq!(z.key_low, 71, "no further than the high key");
        apply(&mut z, &drag(Part::HighKey), (70, 50));
        assert_eq!(z.key_high, 76);
        let mut z = start;
        apply(&mut z, &drag(Part::HighVelocity), (65, 80));
        apply(&mut z, &drag(Part::LowVelocity), (65, 0));
        assert_eq!((z.vel_low, z.vel_high), (0, 127));
        let r = Rect::from_min_max(pos2(0.0, 0.0), pos2(60.0, 40.0));
        assert_eq!(part_at(r, pos2(1.0, 20.0)), Part::LowKey);
        assert_eq!(part_at(r, pos2(59.0, 20.0)), Part::HighKey);
        assert_eq!(part_at(r, pos2(30.0, 1.0)), Part::HighVelocity);
        assert_eq!(part_at(r, pos2(30.0, 39.0)), Part::LowVelocity);
        assert_eq!(part_at(r, pos2(30.0, 20.0)), Part::Middle);
    }
}
