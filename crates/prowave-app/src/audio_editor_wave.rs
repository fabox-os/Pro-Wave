//! The interface of [`prowave_studio::audio_editor_wave`]: paints the waveform and hands the
//! pointer over it to the studio.
pub(crate) use prowave_studio::audio_editor_wave::*;

use crate::audio_editor::View;
use crate::egui_edge::ContextWaker;
use crate::flex_edit::{self};
use crate::model::Project;
use crate::UiState;
use egui::{pos2, vec2, Color32, FontId, Rect, Sense, Stroke, Ui};

pub(crate) fn canvas(ui: &mut Ui, p: &mut Project, s: &mut UiState, t: usize, r: usize) {
    let Some(a) = flex_edit::audio_of(p, t, r) else {
        return;
    };
    let total = a.file.duration_secs().max(MIN_LENGTH);
    let visible = ui.available_width().max(50.0);
    let height = ui.available_height().clamp(90.0, 360.0);
    let (width, pps) = fit(s.audio_editor.zoom, visible, total);
    let flex_view = s.audio_editor.view == View::FlexTime;
    let list = if shows_transients(s) {
        transients(s, &ui.ctx().waker(), p, (t, r))
    } else {
        Vec::new()
    };
    egui::ScrollArea::horizontal()
        .auto_shrink(false)
        .show(ui, |ui| {
            let (rect, resp) = ui.allocate_exact_size(vec2(width, height), Sense::click_and_drag());
            let view = Wave {
                left: rect.left(),
                top: rect.top(),
                bottom: rect.bottom(),
                width,
                pps,
            };
            paint(ui, p, (t, r), rect, &view, &list, flex_view);
            paint_marks(ui, p, s, (t, r), rect, &view);
            interact(ui, p, s, (t, r), &view, &list, &resp);
        });
}

fn paint(
    ui: &Ui,
    p: &Project,
    (t, r): (usize, usize),
    rect: Rect,
    view: &Wave,
    list: &[(f64, f64)],
    flex_view: bool,
) {
    let Some(a) = flex_edit::audio_of(p, t, r) else {
        return;
    };
    let g = ui.painter_at(rect.intersect(ui.clip_rect()));
    g.rect_filled(rect, 2.0, Color32::from_gray(0x1e));
    let wave = Rect::from_min_max(pos2(rect.left(), rect.top() + RULER_H), rect.max);

    // The ruler: bars (and beats when there is room) of the song under the file.
    let clip = ui.clip_rect();
    for bar in bars(p, (t, r), view, clip.left(), clip.right()) {
        g.line_segment(
            [pos2(bar.x, rect.top()), pos2(bar.x, rect.bottom())],
            Stroke::new(1.0, Color32::from_white_alpha(40)),
        );
        g.text(
            pos2(bar.x + 3.0, rect.top() + RULER_H / 2.0),
            egui::Align2::LEFT_CENTER,
            bar.number.to_string(),
            FontId::proportional(10.0),
            Color32::from_gray(0xa0),
        );
        for x in bar.beats {
            g.line_segment(
                [pos2(x, wave.top()), pos2(x, wave.bottom())],
                Stroke::new(1.0, Color32::from_white_alpha(12)),
            );
        }
    }

    // The waveform, as loud as the region gain makes it.
    if let Some(peaks) = a.peaks.get().filter(|x| !x.is_empty()) {
        let gain = 10f32.powf(p.tracks[t].regions[r].params.gain_db / 20.0);
        let mut x = rect.left().max(clip.left()).floor();
        let right = rect.right().min(clip.right());
        while x < right {
            let (min, max) = column(peaks, view, x);
            let half = wave.height() / 2.0 - 2.0;
            let mid = wave.center().y;
            g.line_segment(
                [
                    pos2(x, mid - (max * gain).min(1.0) * half),
                    pos2(x, mid - (min * gain).max(-1.0) * half + 1.0),
                ],
                Stroke::new(1.0, Color32::from_rgb(0x9a, 0xc8, 0xff)),
            );
            x += 1.0;
        }
    } else {
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(100));
    }

    // What the region does not play is dimmed; its edges can be dragged.
    let (start, len) = a.part();
    let sr = f64::from(a.file.sample_rate.max(1));
    let (from, to) = (view.x(start as f64 / sr), view.x((start + len) as f64 / sr));
    for dim in [
        Rect::from_min_max(wave.min, pos2(from, wave.bottom())),
        Rect::from_min_max(pos2(to, wave.top()), wave.max),
    ] {
        if dim.width() > 0.5 {
            g.rect_filled(dim, 0.0, Color32::from_black_alpha(150));
        }
    }
    for x in [from + 1.0, to - 1.0] {
        g.line_segment(
            [pos2(x, wave.top()), pos2(x, wave.bottom())],
            Stroke::new(2.0, Color32::from_rgb(0x60, 0xd0, 0x70)),
        );
    }

    for (_, at) in list {
        let x = view.x(*at);
        g.line_segment(
            [pos2(x, wave.top()), pos2(x, wave.bottom())],
            Stroke::new(1.0, Color32::from_white_alpha(110)),
        );
    }
    if let Some(f) = a.flex.as_ref().filter(|_| flex_view) {
        for m in &f.markers {
            let x = view.x(m.dst);
            let orange = Color32::from_rgb(0xff, 0xa8, 0x28);
            g.line_segment(
                [pos2(x, wave.top()), pos2(x, wave.bottom())],
                Stroke::new(1.5, orange),
            );
            g.add(egui::Shape::convex_polygon(
                vec![
                    pos2(x - 5.0, wave.top()),
                    pos2(x + 5.0, wave.top()),
                    pos2(x, wave.top() + 7.0),
                ],
                orange,
                Stroke::NONE,
            ));
        }
    }
}

/// The selection and the anchor, over the waveform.
fn paint_marks(ui: &Ui, p: &Project, s: &UiState, at: (usize, usize), rect: Rect, view: &Wave) {
    let Some(a) = flex_edit::audio_of(p, at.0, at.1) else {
        return;
    };
    let g = ui.painter_at(rect.intersect(ui.clip_rect()));
    if let Some((from, to)) = s.audio_editor.selection_of(a) {
        let x = view.x(from)..=view.x(to).max(view.x(from) + 1.0);
        g.rect_filled(
            Rect::from_x_y_ranges(x, rect.top() + RULER_H..=rect.bottom()),
            0.0,
            Color32::from_white_alpha(45),
        );
    }
    let x = view.x(crate::audio_editor::file_ops::anchor(p, at));
    let bottom = rect.bottom();
    g.add(egui::Shape::convex_polygon(
        vec![
            pos2(x, bottom - 9.0),
            pos2(x + 6.0, bottom),
            pos2(x - 6.0, bottom),
        ],
        Color32::from_rgb(0xff, 0xd0, 0x40),
        Stroke::NONE,
    ));
}

fn interact(
    ui: &Ui,
    p: &mut Project,
    s: &mut UiState,
    at: (usize, usize),
    view: &Wave,
    list: &[(f64, f64)],
    resp: &egui::Response,
) {
    let hover = resp
        .hover_pos()
        .and_then(|pt| hit(p, s, at, view, list, (pt.x, pt.y)));
    if hover.is_some() || s.audio_editor.drag.is_some() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
    }
    if resp.drag_started() {
        s.audio_editor.drag = None;
        if let Some(pt) = ui.input(|i| i.pointer.press_origin()) {
            drag_start(p, s, at, view, list, (pt.x, pt.y));
        }
    }
    let Some(pt) = resp.interact_pointer_pos() else {
        return;
    };
    if s.audio_editor.drag.is_some() {
        if resp.dragged() {
            drag_to(p, s, at, view, list, pt.x);
        }
        if resp.drag_stopped() {
            drag_end(s);
        }
        return;
    }
    let secondary = resp.secondary_clicked();
    let double = resp.double_clicked();
    if resp.clicked() || secondary || double {
        let kind = Click { secondary, double };
        click(p, s, at, view, list, (pt.x, pt.y), kind);
    }
}
