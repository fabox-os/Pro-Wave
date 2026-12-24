//! ChromaVerb's display (Logic: ChromaVerb): the room's name and how long each part of the
//! spectrum rings, drawn from the decay and damping settings.

use crate::fx_curves::decay_at;
use crate::fxp_common::Ctl;
use egui::{pos2, vec2, Align2, Color32, FontId, Pos2, Sense, Stroke, Ui};

/// The parameter that names the room.
const ROOM: usize = 0;

pub(crate) fn display(ui: &mut Ui, ctl: &Ctl) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 130.0), Sense::hover());
    let g = ui.painter_at(rect);
    g.rect_filled(rect, 6.0, Color32::from_rgb(0x14, 0x10, 0x1e));
    let values = ctl.values();
    let longest = (0..=60)
        .map(|i| decay_at(&values, 20.0 * 1000f32.powf(i as f32 / 60.0)))
        .fold(0.5, f32::max);
    let points: Vec<Pos2> = (0..=60)
        .map(|i| {
            let t = i as f32 / 60.0;
            let secs = decay_at(&values, 20.0 * 1000f32.powf(t));
            pos2(
                rect.left() + rect.width() * t,
                rect.bottom() - 6.0 - (rect.height() - 34.0) * secs / longest,
            )
        })
        .collect();
    // Coloured bars under the line, low to high.
    for (i, p) in points.iter().enumerate() {
        let hue = 0.75 - 0.6 * i as f32 / 60.0;
        let color = egui::ecolor::Hsva::new(hue, 0.6, 0.8, 0.45);
        g.line_segment(
            [pos2(p.x, rect.bottom() - 4.0), *p],
            Stroke::new(4.0, Color32::from(color)),
        );
    }
    g.add(egui::Shape::line(points, Stroke::new(1.6, ctl.accent)));
    g.text(
        rect.left_top() + vec2(10.0, 6.0),
        Align2::LEFT_TOP,
        crate::fx_ui::param_text(ctl.insert.kind, ctl.info(ROOM), ctl.value(ROOM)),
        FontId::proportional(17.0),
        Color32::WHITE,
    );
    g.text(
        rect.right_top() + vec2(-10.0, 6.0),
        Align2::RIGHT_TOP,
        format!("{longest:.1} s"),
        FontId::monospace(11.0),
        Color32::from_gray(0xb0),
    );
}
