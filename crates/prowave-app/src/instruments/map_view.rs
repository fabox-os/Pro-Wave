//! The interface of [`prowave_studio::instruments::map_view`].
pub(crate) use prowave_studio::instruments::map_view::*;

use super::common::hold_key;
use super::mapping::Mapping;
#[cfg(test)]
use super::mapping::ZoneDef;
use crate::drum_machine_ui::key_name;
use crate::UiState;
#[cfg(test)]
use egui::Pos2;
use egui::{pos2, vec2, Color32, Rect, Sense, Stroke, StrokeKind, Ui};

/// Which part of a zone drawn in `r` a press at `p` takes hold of.
#[cfg(test)]
pub fn part_at(r: Rect, p: Pos2) -> Part {
    part_of([r.left(), r.top(), r.right(), r.bottom()], (p.x, p.y))
}

fn rect_of([left, top, right, bottom]: [f32; 4]) -> Rect {
    Rect::from_min_max(pos2(left, top), pos2(right, bottom))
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
    let axis = Axis {
        left: rect.left(),
        top: rect.top(),
        height: rect.height(),
    };
    let pressed = response.is_pointer_button_down_on() && ui.input(|i| i.pointer.primary_pressed());
    if let Some(pos) = response.interact_pointer_pos() {
        if pressed {
            *drag = press(mapping, group, zone, &axis, (pos.x, pos.y));
        }
        if response.dragged() {
            if let Some(d) = drag {
                if let Some(z) = mapping.zones.get_mut(d.zone) {
                    apply(z, d, axis.at((pos.x, pos.y)));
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
        let r = rect_of(axis.zone(z));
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
