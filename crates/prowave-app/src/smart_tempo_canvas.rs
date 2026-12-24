//! The interface of [`prowave_studio::smart_tempo_canvas`].
pub(crate) use prowave_studio::smart_tempo_canvas::*;

use crate::smart_tempo_beats::Beats;
use egui::{pos2, vec2, Align2, Color32, FontId, Rect, Sense, Stroke, Ui};

/// The picture with the beats over it (every bar's first beat lit) and the tempo curve.
pub(crate) fn canvas(
    ui: &mut Ui,
    beats: &mut Beats,
    view: &mut CanvasView,
    zoom: f32,
    secs: f64,
    num: usize,
    picture: &dyn Fn(f32) -> Option<(f32, f32)>,
) {
    let visible = ui.available_width().max(50.0);
    let (width, offset) = view.fit(zoom, visible, secs);
    let shown = egui::ScrollArea::horizontal()
        .id_salt("tempo_canvas")
        .horizontal_scroll_offset(offset)
        .show(ui, |ui| {
            let (rect, resp) =
                ui.allocate_exact_size(vec2(width, WAVE_H + CURVE_H), Sense::click_and_drag());
            let at = Layout {
                left: rect.left(),
                top: rect.top(),
                width: rect.width(),
                secs,
            };
            if resp.drag_started() {
                view.drag = None;
                if let Some(pt) = ui.input(|i| i.pointer.press_origin()) {
                    drag_start(beats, view, &at, pt.x);
                }
            }
            if let (Some(pt), true) = (resp.interact_pointer_pos(), resp.dragged()) {
                drag_to(beats, view, &at, pt.x);
            }
            if resp.drag_stopped() {
                view.drag = None;
            }
            if let Some(pt) = resp.interact_pointer_pos() {
                let kind = Click {
                    secondary: resp.secondary_clicked(),
                    double: resp.double_clicked(),
                };
                if kind.double || kind.secondary || resp.clicked() {
                    click(beats, view, &at, pt.x, kind, num);
                }
            }
            paint(ui, &at, rect, beats, num, picture);
            if let Some((from, to)) = view.selection {
                let span = at.x(from)..=at.x(to);
                let chosen = Rect::from_x_y_ranges(span, rect.y_range());
                let painter = ui.painter_at(rect.intersect(ui.clip_rect()));
                painter.rect_filled(chosen, 0.0, Color32::from_white_alpha(45));
            }
        });
    view.scrolled(shown.state.clamped_offset().x, width, secs);
}

fn paint(
    ui: &Ui,
    at: &Layout,
    rect: Rect,
    beats: &Beats,
    num: usize,
    picture: &dyn Fn(f32) -> Option<(f32, f32)>,
) {
    let g = ui.painter_at(rect.intersect(ui.clip_rect()));
    g.rect_filled(rect, 4.0, Color32::from_rgb(0x22, 0x22, 0x26));
    let wave = Rect::from_min_size(rect.min, vec2(rect.width(), WAVE_H));
    let clip = ui.clip_rect();
    let (from, to) = (rect.left().max(clip.left()), rect.right().min(clip.right()));
    let mid = wave.center().y;
    let h = wave.height() * 0.45;
    let mut x = from.floor();
    while x < to {
        if let Some((lo, hi)) = picture(((x - rect.left()) / rect.width()).max(0.0)) {
            g.line_segment(
                [pos2(x, mid - hi * h), pos2(x, mid - lo * h)],
                Stroke::new(1.0, Color32::from_rgb(0x6a, 0x9c, 0xe8)),
            );
        }
        x += 1.0;
    }
    for mark in at.marks(beats, num, from, to) {
        let bar = mark.bar.is_some();
        let colour = if bar {
            Color32::from_rgb(0xff, 0xd0, 0x40)
        } else if !mark.upbeat {
            Color32::from_white_alpha(70)
        } else {
            Color32::from_white_alpha(30)
        };
        g.line_segment(
            [pos2(mark.x, wave.top()), pos2(mark.x, wave.bottom())],
            Stroke::new(if bar { 1.5 } else { 1.0 }, colour),
        );
        if let Some(number) = mark.bar {
            g.text(
                pos2(mark.x + 3.0, wave.top() + 2.0),
                Align2::LEFT_TOP,
                format!("{number}"),
                FontId::proportional(10.0),
                colour,
            );
        }
    }
    // The tempo curve, in a band under the waveform.
    let Some(curve) = at.curve(beats, from, to) else {
        return;
    };
    let green = Color32::from_rgb(0x6c, 0xd8, 0x7a);
    let points = curve.points.iter().map(|&(x, y)| pos2(x, y)).collect();
    g.add(egui::Shape::line(points, Stroke::new(1.5, green)));
    g.text(
        pos2(from + 4.0, wave.bottom() + 2.0),
        Align2::LEFT_TOP,
        format!("{:.0}–{:.0} BPM", curve.low, curve.high),
        FontId::proportional(9.5),
        green,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clicking_the_editor_adds_a_beat() {
        let mut beats = Beats::new(vec![0.5, 1.0, 1.5]);
        let mut h = crate::ui_test::Harness::new(600.0, 200.0);
        let picture = |_: f32| None;
        let mut view = CanvasView::default();
        let mut draw = |ui: &mut Ui| canvas(ui, &mut beats, &mut view, 0.0, 3.0, 4, &picture);
        h.settle(&mut draw);
        h.click(pos2(450.0, 50.0), &mut draw);
        assert_eq!(beats.beats.len(), 4);
        assert!((beats.beats[3] - 2.25).abs() < 0.05, "{:?}", beats.beats);
    }
}
