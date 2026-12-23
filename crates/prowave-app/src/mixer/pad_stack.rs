//! The track stack of a Drum Machine in the Mixer (Logic: Drum Machine Designer's summing
//! stack). Each pad is a track with a strip of its own; a triangle on the main track's strip
//! shows or hides them, as the stack's arrow in the Tracks area does.

use egui::{pos2, vec2, Color32, Painter, Rect, Sense, Ui};

use super::*;

/// The triangle that opens and closes the stack, on the strip of its main track.
pub(super) fn disclosure(
    ui: &Ui,
    g: &Painter,
    strip: Rect,
    key: StripKey,
    p: &mut Project,
    r: &Rows,
) {
    let StripKey::Track(t) = key else { return };
    let (Some(icon_top), Some(shown)) = (r.icon, pad_triangle(p, t)) else {
        return;
    };
    let at = Rect::from_center_size(pos2(strip.left() + 13.0, icon_top + 12.0), vec2(18.0, 18.0));
    let resp = ui
        .interact(at, id("pad_stack", t), Sense::click())
        .on_hover_text(tr("Show or hide the strips of the pads"));
    if resp.clicked() {
        toggle_pads(p, t);
    }
    let c = at.center();
    let points = if shown {
        [
            c + vec2(-5.0, -3.0),
            c + vec2(5.0, -3.0),
            c + vec2(0.0, 4.0),
        ]
    } else {
        [
            c + vec2(-3.0, -5.0),
            c + vec2(4.0, 0.0),
            c + vec2(-3.0, 5.0),
        ]
    };
    g.add(egui::Shape::convex_polygon(
        points.to_vec(),
        if resp.hovered() { Color32::WHITE } else { TEXT },
        egui::Stroke::NONE,
    ));
}

#[cfg(test)]
mod tests;
