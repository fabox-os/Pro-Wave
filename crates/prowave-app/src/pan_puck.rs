//! The pan control of a stereo channel strip (Logic: right-click the Pan knob for Balance or
//! Stereo Pan). In Stereo Pan the knob moves the middle of the stereo image and the ring round
//! it sets how wide the image is; a width below zero swaps left and right. Binaural Pan is not
//! offered.

use egui::{pos2, vec2, Color32, CursorIcon, Painter, Pos2, Rect, Sense, Shape, Stroke, Ui};

use crate::i18n::{tr, trf};
use crate::native_popup::Item;

/// The radius of the width ring round a knob of radius 12.
const RING: f32 = 16.0;
/// The knob's angle at full left or right, in degrees from straight up.
const SWING: f32 = 135.0;
const NORMAL: Color32 = Color32::from_rgb(0x58, 0xd0, 0x50);
const SWAPPED: Color32 = Color32::from_rgb(0xf0, 0x90, 0x28);

#[derive(Clone, Copy)]
enum Mode {
    Balance,
    Stereo,
}

/// The right-click menu of a pan knob. Returns the new width when the mode was changed: `None`
/// inside is Balance.
pub(crate) fn mode_menu(resp: &egui::Response, width: Option<f32>) -> Option<Option<f32>> {
    let picked = crate::native_popup::context_menu(resp, || {
        vec![
            Item::checked(tr("Balance"), width.is_none(), Mode::Balance),
            Item::checked(tr("Stereo Pan"), width.is_some(), Mode::Stereo),
        ]
    })?;
    match (picked, width) {
        (Mode::Balance, Some(_)) => Some(None),
        (Mode::Stereo, None) => Some(Some(1.0)),
        _ => None,
    }
}

fn point(c: Pos2, at: f32) -> Pos2 {
    let a = (-90.0 + at * SWING).to_radians();
    c + vec2(a.cos(), a.sin()) * RING
}

/// The arc from the left edge of the image to its right edge, cut at the ends of the swing.
fn arc(c: Pos2, pan: f32, width: f32) -> Vec<Pos2> {
    let lo = (pan - width.abs()).clamp(-1.0, 1.0);
    let hi = (pan + width.abs()).clamp(-1.0, 1.0);
    let steps = (((hi - lo) * 16.0).ceil() as usize).max(1);
    (0..=steps)
        .map(|k| point(c, lo + (hi - lo) * k as f32 / steps as f32))
        .collect()
}

/// Draws the width ring and applies a drag or double-click on it. It has to be called before
/// the knob is interacted with, so the knob wins where they overlap. Returns the new width.
pub(crate) fn width_ring(
    ui: &Ui,
    g: &Painter,
    c: Pos2,
    id: egui::Id,
    pan: f32,
    width: f32,
) -> Option<f32> {
    let r = Rect::from_center_size(c, vec2(2.0 * RING + 4.0, 2.0 * RING + 4.0));
    let resp = ui.interact(r, id.with("width"), Sense::click_and_drag());
    let mut new = None;
    if resp.dragged() {
        new = Some((width - resp.drag_delta().y * 0.01).clamp(-1.0, 1.0));
    }
    if resp.double_clicked() {
        new = Some(1.0);
    }
    if resp.hovered() || resp.dragged() {
        ui.ctx().set_cursor_icon(CursorIcon::ResizeVertical);
    }
    let shown = new.unwrap_or(width);
    let color = if shown < 0.0 { SWAPPED } else { NORMAL };
    g.add(Shape::line(
        vec_of(c),
        Stroke::new(1.0, Color32::from_gray(0x1a)),
    ));
    g.add(Shape::line(arc(c, pan, shown), Stroke::new(2.5, color)));
    // Dots at the ends of the image.
    for side in [-1.0f32, 1.0] {
        let at = (pan + side * shown.abs()).clamp(-1.0, 1.0);
        g.circle_filled(point(c, at), 2.0, color);
    }
    resp.on_hover_text(trf("Stereo width {}", &[&width_text(shown)]));
    new
}

/// The empty track of the ring.
fn vec_of(c: Pos2) -> Vec<Pos2> {
    (0..=24)
        .map(|k| point(c, -1.0 + k as f32 / 12.0))
        .map(|p| pos2(p.x, p.y))
        .collect()
}

/// The width as Logic counts it: -64..63 style numbers are for the position; the width reads
/// as a percentage.
fn width_text(width: f32) -> String {
    format!("{:.0} %", width * 100.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ring_shows_the_image_between_its_two_edges() {
        let c = pos2(0.0, 0.0);
        // Full width in the middle: the whole swing, from 7 to 5 o'clock.
        let full = arc(c, 0.0, 1.0);
        assert!(full[0].x < 0.0 && full[0].y > 0.0);
        assert!(full[full.len() - 1].x > 0.0 && full[full.len() - 1].y > 0.0);
        // No width: one point, at the position.
        let mono = arc(c, 0.0, 0.0);
        assert!(mono.iter().all(|p| p.x.abs() < 1e-3 && p.y < 0.0));
    }

    #[test]
    fn dragging_the_ring_changes_the_width_and_a_double_click_restores_it() {
        let c = pos2(100.0, 100.0);
        let width = std::cell::Cell::new(1.0f32);
        let mut h = crate::ui_test::Harness::new(200.0, 200.0);
        let id = egui::Id::unique("ring");
        let mut draw = |ui: &mut Ui| {
            let g = ui.painter().clone();
            if let Some(w) = width_ring(ui, &g, c, id, 0.0, width.get()) {
                width.set(w);
            }
        };
        h.settle(&mut draw);
        let at = c + vec2(0.0, -RING);
        h.drag(
            &[at, at + vec2(0.0, 40.0), at + vec2(0.0, 80.0)],
            egui::PointerButton::Primary,
            &mut draw,
        );
        h.click(at, &mut draw);
        h.click(at, &mut draw);
        assert_eq!(width.get(), 1.0);
        h.drag(
            &[at, at + vec2(0.0, 100.0), at + vec2(0.0, 160.0)],
            egui::PointerButton::Primary,
            &mut draw,
        );
        assert!(width.get() < 0.0, "{}", width.get());
    }
}
