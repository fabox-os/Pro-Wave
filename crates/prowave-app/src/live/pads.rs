//! The Remix FX pads: hold and drag on a pad for its effect; across is the first value of the
//! effect and up is the second.
use crate::i18n::tr;
use crate::UiState;
use egui::{pos2, vec2, Color32, Rect, Sense, Stroke, StrokeKind, Ui};
use prowave_engine::live::Pad;

const SIDE: f32 = 112.0;

/// The names of the pads, in the order of [`prowave_engine::live::Remix`].
pub(super) const NAMES: [&str; 4] = ["Gater", "Filter", "Repeater", "Reverse"];

/// The pad after a frame: `at` is where it is held (0 to 1 across and up), if it is.
fn next(pad: Pad, at: Option<(f32, f32)>, latch: bool) -> Pad {
    match at {
        Some((x, y)) => Pad { on: true, x, y },
        None => Pad {
            on: pad.on && latch,
            ..pad
        },
    }
}

pub(super) fn show(ui: &mut Ui, s: &mut UiState) {
    let live = &mut s.live;
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(tr("Remix FX")).strong());
        ui.checkbox(&mut live.latch, tr("Latch"));
    });
    let latch = live.latch;
    let mut remix = live.remix;
    ui.horizontal(|ui| {
        let pads = [
            &mut remix.gate,
            &mut remix.filter,
            &mut remix.repeater,
            &mut remix.reverse,
        ];
        for (pad, name) in pads.into_iter().zip(NAMES) {
            ui.vertical(|ui| {
                let (rect, response) =
                    ui.allocate_exact_size(vec2(SIDE, SIDE), Sense::click_and_drag());
                let held = response
                    .is_pointer_button_down_on()
                    .then(|| response.interact_pointer_pos())
                    .flatten()
                    .map(|at| {
                        let x = ((at.x - rect.left()) / rect.width()).clamp(0.0, 1.0);
                        let y = ((rect.bottom() - at.y) / rect.height()).clamp(0.0, 1.0);
                        (x, y)
                    });
                *pad = next(*pad, held, latch);
                paint(ui, rect, *pad);
                ui.label(tr(name));
            });
            ui.add_space(6.0);
        }
    });
    live.remix = remix;
}

fn paint(ui: &Ui, rect: Rect, pad: Pad) {
    let g = ui.painter_at(rect);
    let fill = if pad.on {
        Color32::from_rgb(0x2a, 0x4a, 0x78)
    } else {
        crate::theme::GRID_BG
    };
    g.rect_filled(rect, 4.0, fill);
    g.rect_stroke(
        rect,
        4.0,
        Stroke::new(1.0, Color32::from_gray(0x70)),
        StrokeKind::Inside,
    );
    if pad.on {
        let at = pos2(
            rect.left() + pad.x * rect.width(),
            rect.bottom() - pad.y * rect.height(),
        );
        let line = Stroke::new(1.0, Color32::from_gray(0xb0));
        g.line_segment([pos2(at.x, rect.top()), pos2(at.x, rect.bottom())], line);
        g.line_segment([pos2(rect.left(), at.y), pos2(rect.right(), at.y)], line);
        g.circle_filled(at, 5.0, Color32::WHITE);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pad_is_on_while_held_and_latch_keeps_it() {
        let held = next(Pad::default(), Some((0.25, 0.75)), false);
        assert!(held.on && held.x == 0.25 && held.y == 0.75);
        assert!(!next(held, None, false).on);
        assert!(next(held, None, true).on);
        assert!(!next(Pad::default(), None, true).on, "never on by itself");
    }
}
