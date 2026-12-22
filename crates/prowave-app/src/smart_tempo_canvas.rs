//! The picture of the Smart Tempo Editor: the waveform with the beats over it, edited with the
//! pointer, and the tempo curve under it.
use crate::smart_tempo_beats::Beats;
use egui::{pos2, vec2, Align2, Color32, FontId, Rect, Sense, Stroke, Ui};

/// How near the pointer has to be to take hold of a beat, in points.
const GRAB: f32 = 5.0;

/// Where the picture is scrolled and what is selected in it.
#[derive(Default, Clone, PartialEq, Debug)]
pub(crate) struct CanvasView {
    /// The time at the left edge, in seconds into the file.
    pub(crate) left: f64,
    /// How many seconds the picture showed when it was last drawn.
    pub(crate) visible: f64,
    /// The stretch the selection commands chose.
    pub(crate) selection: Option<(f64, f64)>,
    /// The beat being dragged.
    drag: Option<usize>,
}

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
    const WAVE_H: f32 = 110.0;
    const CURVE_H: f32 = 40.0;
    let visible = ui.available_width().max(50.0);
    let width = if zoom > 0.0 {
        ((secs * f64::from(zoom)) as f32).clamp(visible, 100_000.0)
    } else {
        visible
    };
    view.visible = secs * f64::from((visible / width).min(1.0));
    view.left = view.left.clamp(0.0, (secs - view.visible).max(0.0));
    let offset = (view.left / secs) as f32 * width;
    let shown = egui::ScrollArea::horizontal()
        .id_salt("tempo_canvas")
        .horizontal_scroll_offset(offset)
        .show(ui, |ui| {
            let (rect, resp) =
                ui.allocate_exact_size(vec2(width, WAVE_H + CURVE_H), Sense::click_and_drag());
            let x_of = |t: f64| rect.left() + (t / secs) as f32 * rect.width();
            let t_of = |x: f32| f64::from((x - rect.left()) / rect.width()) * secs;
            let hit = |beats: &Beats, x: f32| {
                beats
                    .scaled()
                    .iter()
                    .enumerate()
                    .map(|(i, b)| (i, (x_of(*b) - x).abs()))
                    .filter(|(_, d)| *d <= GRAB)
                    .min_by(|a, b| a.1.total_cmp(&b.1))
                    .map(|(i, _)| i)
            };
            if resp.drag_started() {
                view.drag = ui
                    .input(|i| i.pointer.press_origin())
                    .and_then(|pt| hit(beats, pt.x));
            }
            if let (Some(i), Some(pt), true) =
                (view.drag, resp.interact_pointer_pos(), resp.dragged())
            {
                beats.move_to(i, t_of(pt.x));
            }
            if resp.drag_stopped() {
                view.drag = None;
            }
            if let Some(pt) = resp.interact_pointer_pos() {
                let at = hit(beats, pt.x);
                if resp.double_clicked() {
                    if let Some(i) = at {
                        beats.set_downbeat(i, num);
                    }
                } else if resp.clicked() && at.is_none() {
                    view.selection = None;
                    beats.add(t_of(pt.x));
                } else if resp.secondary_clicked() {
                    if let Some(i) = at {
                        beats.remove(i);
                    }
                }
            }
            paint(ui, rect, WAVE_H, beats, secs, num, picture);
            if let Some((from, to)) = view.selection {
                let span = x_of(from)..=x_of(to);
                let chosen = Rect::from_x_y_ranges(span, rect.y_range());
                let painter = ui.painter_at(rect.intersect(ui.clip_rect()));
                painter.rect_filled(chosen, 0.0, Color32::from_white_alpha(45));
            }
        });
    view.left = f64::from(shown.state.clamped_offset().x / width) * secs;
}

fn paint(
    ui: &Ui,
    rect: Rect,
    wave_h: f32,
    beats: &Beats,
    secs: f64,
    num: usize,
    picture: &dyn Fn(f32) -> Option<(f32, f32)>,
) {
    let g = ui.painter_at(rect.intersect(ui.clip_rect()));
    g.rect_filled(rect, 4.0, Color32::from_rgb(0x22, 0x22, 0x26));
    let wave = Rect::from_min_size(rect.min, vec2(rect.width(), wave_h));
    let x_of = |t: f64| rect.left() + (t / secs) as f32 * rect.width();
    let mid = wave.center().y;
    let h = wave.height() * 0.45;
    let mut x = rect.left().max(ui.clip_rect().left()).floor();
    while x < rect.right().min(ui.clip_rect().right()) {
        if let Some((lo, hi)) = picture(((x - rect.left()) / rect.width()).max(0.0)) {
            g.line_segment(
                [pos2(x, mid - hi * h), pos2(x, mid - lo * h)],
                Stroke::new(1.0, Color32::from_rgb(0x6a, 0x9c, 0xe8)),
            );
        }
        x += 1.0;
    }
    for (k, b) in beats.scaled().iter().enumerate() {
        let x = x_of(*b);
        let counted = k.checked_sub(beats.downbeat);
        let bar = counted.is_some_and(|c| c % num == 0);
        let colour = if bar {
            Color32::from_rgb(0xff, 0xd0, 0x40)
        } else if counted.is_some() {
            Color32::from_white_alpha(70)
        } else {
            Color32::from_white_alpha(30)
        };
        g.line_segment(
            [pos2(x, wave.top()), pos2(x, wave.bottom())],
            Stroke::new(if bar { 1.5 } else { 1.0 }, colour),
        );
        if let Some(c) = counted.filter(|_| bar) {
            g.text(
                pos2(x + 3.0, wave.top() + 2.0),
                Align2::LEFT_TOP,
                format!("{}", c / num + 1),
                FontId::proportional(10.0),
                colour,
            );
        }
    }
    // The tempo curve, in a band under the waveform.
    let curve = beats.curve();
    let low = curve.iter().map(|x| x.1).fold(f64::MAX, f64::min);
    let high = curve.iter().map(|x| x.1).fold(0.0, f64::max);
    if curve.is_empty() {
        return;
    }
    let (low, high) = (low - 5.0, high + 5.0);
    let y_of = |bpm: f64| {
        rect.bottom()
            - 4.0
            - ((bpm - low) / (high - low)) as f32 * (rect.bottom() - wave.bottom() - 8.0)
    };
    let green = Color32::from_rgb(0x6c, 0xd8, 0x7a);
    let mut points = Vec::with_capacity(curve.len() * 2);
    let ends = beats.edited();
    for (i, (at, bpm)) in curve.iter().enumerate() {
        let end = ends.get(i + 1).copied().unwrap_or(*at);
        points.push(pos2(x_of(*at), y_of(*bpm)));
        points.push(pos2(x_of(end), y_of(*bpm)));
    }
    g.add(egui::Shape::line(points, Stroke::new(1.5, green)));
    g.text(
        pos2(
            wave.left().max(ui.clip_rect().left()) + 4.0,
            wave.bottom() + 2.0,
        ),
        Align2::LEFT_TOP,
        format!("{:.0}–{:.0} BPM", low + 5.0, high - 5.0),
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
