//! ChromaVerb's display (Logic: ChromaVerb): the room's name and how long each part of the
//! spectrum rings, drawn from the decay and damping settings.

use crate::fxp_common::Ctl;
use egui::{pos2, vec2, Align2, Color32, FontId, Pos2, Sense, Stroke, Ui};

// Parameter positions of ChromaVerb.
const ROOM: usize = 0;
const DECAY: usize = 3;
const LOW_DECAY: usize = 9;
const LOW_FREQ: usize = 10;
const MID_DECAY: usize = 11;
const HIGH_DECAY: usize = 12;
const HIGH_FREQ: usize = 13;

/// The decay time at `hz`, in seconds: the three bands, blended over an octave at each corner.
pub(crate) fn decay_at(ctl: &Ctl, hz: f32) -> f32 {
    let blend = |corner: f32| ((hz / corner).log2() + 0.5).clamp(0.0, 1.0);
    let (low, mid, high) = (
        ctl.value(LOW_DECAY),
        ctl.value(MID_DECAY),
        ctl.value(HIGH_DECAY),
    );
    let low_to_mid = low + (mid - low) * blend(ctl.value(LOW_FREQ));
    let ratio = low_to_mid + (high - low_to_mid) * blend(ctl.value(HIGH_FREQ));
    ctl.value(DECAY) * ratio
}

pub(crate) fn display(ui: &mut Ui, ctl: &Ctl) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 130.0), Sense::hover());
    let g = ui.painter_at(rect);
    g.rect_filled(rect, 6.0, Color32::from_rgb(0x14, 0x10, 0x1e));
    let longest = (0..=60)
        .map(|i| decay_at(ctl, 20.0 * 1000f32.powf(i as f32 / 60.0)))
        .fold(0.5, f32::max);
    let points: Vec<Pos2> = (0..=60)
        .map(|i| {
            let t = i as f32 / 60.0;
            let secs = decay_at(ctl, 20.0 * 1000f32.powf(t));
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
