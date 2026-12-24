//! The interface of [`prowave_studio::automation`].
pub(crate) use prowave_studio::automation::*;

use crate::i18n::{tr, trf};
use crate::model::{AutoMode, AutoTarget, Project};
use crate::UiState;
use egui::{pos2, vec2, Align2, Color32, FontId, Sense, Shape, Stroke, StrokeKind, Ui};
use prowave_studio::automation_editor::{self as editor, Plot};

/// The editor's drawing area height.
const CANVAS_H: f32 = 190.0;

/// The Automation editor: a window with the lanes of one track.
pub fn show(ctx: &egui::Context, p: &mut Project, s: &mut UiState) {
    let Some(ti) = s.mixer.auto_editor.track else {
        return;
    };
    if ti >= p.tracks.len() {
        s.mixer.auto_editor.track = None;
        return;
    }
    s.mixer.auto_editor.open_range(p);
    let mut open = true;
    let title = trf("Automation: {}", &[&p.tracks[ti].name]);
    let beat_now = p.position_beats;
    egui::Window::new(title)
        .id(egui::Id::unique("automation_editor"))
        .open(&mut open)
        .default_size([680.0, 330.0])
        .show(ctx, |ui| {
            let mut mode = p.tracks[ti].auto.mode;
            let mut target = editor::shown_target(&p.tracks[ti]);
            ui.horizontal(|ui| {
                ui.label(tr("Mode"));
                egui::ComboBox::from_id_salt("auto_mode")
                    .selected_text(tr(mode.label()))
                    .show_ui(ui, |ui| {
                        for m in AutoMode::ALL {
                            ui.selectable_value(&mut mode, m, tr(m.label()));
                        }
                    });
                ui.label(tr("Parameter"));
                let t = &p.tracks[ti];
                egui::ComboBox::from_id_salt("auto_param")
                    .selected_text(lane_label(t, target))
                    .width(190.0)
                    .show_ui(ui, |ui| {
                        for c in editor::targets(t) {
                            ui.selectable_value(&mut target, c, editor::target_text(t, c));
                        }
                    });
                ui.separator();
                let ed = &mut s.mixer.auto_editor;
                if ui.button("−").on_hover_text(tr("Zoom Out")).clicked() {
                    ed.zoom_out();
                }
                if ui.button("+").on_hover_text(tr("Zoom In")).clicked() {
                    ed.zoom_in();
                }
                if ui.button("◀").clicked() {
                    ed.back();
                }
                if ui.button("▶").clicked() {
                    ed.forward();
                }
                ui.separator();
                if ui.button(tr("Clear Lane")).clicked() {
                    editor::clear_lane(&mut p.tracks[ti], target);
                }
            });
            if mode != p.tracks[ti].auto.mode {
                set_mode(&mut p.tracks[ti], mode, beat_now);
            }
            p.tracks[ti].auto.shown = target;
            canvas(ui, p, &mut s.mixer.auto_editor, ti, target);
            let n = p.tracks[ti].auto.lane(target).len();
            ui.horizontal(|ui| {
                ui.label(trf("{} points", &[&n]));
                ui.weak(tr("Shift-drag a diamond for two curve handles"));
            });
        });
    if !open {
        s.mixer.auto_editor.close();
    }
}

/// The lane's drawing area and its mouse editing.
fn canvas(ui: &mut Ui, p: &mut Project, ed: &mut AutoEditor, ti: usize, target: AutoTarget) {
    let width = ui.available_width().max(200.0);
    let (rect, resp) = ui.allocate_exact_size(vec2(width, CANVAS_H), Sense::click_and_drag());
    let g = ui.painter_at(rect);
    g.rect_filled(rect, 3.0, Color32::from_gray(0x24));
    let (from, span) = (ed.from, ed.span.max(1.0));
    let plot = Plot {
        left: rect.left(),
        top: rect.top(),
        width: rect.width(),
        height: rect.height(),
        from,
        span,
        target,
    };
    // Bar lines.
    for bar in p.bars_in(from, from + span) {
        let x = rect.left() + ((bar.start - from) / span) as f32 * rect.width();
        if x < rect.left() || x > rect.right() {
            continue;
        }
        g.line_segment(
            [pos2(x, rect.top()), pos2(x, rect.bottom())],
            Stroke::new(1.0, Color32::from_gray(0x36)),
        );
        if span <= 128.0 || bar.bar0 % 4 == 0 {
            g.text(
                pos2(x + 3.0, rect.top() + 2.0),
                Align2::LEFT_TOP,
                format!("{}", bar.bar0 + 1),
                FontId::proportional(10.0),
                Color32::from_gray(0x80),
            );
        }
    }
    // Value lines: 0 dB, or the centre.
    for m in editor::marks(target) {
        let y = plot.pos(from, *m).1;
        g.line_segment(
            [pos2(rect.left(), y), pos2(rect.right(), y)],
            Stroke::new(1.0, Color32::from_gray(if *m == 0.0 { 0x4a } else { 0x30 })),
        );
        g.text(
            pos2(rect.right() - 4.0, y - 1.0),
            Align2::RIGHT_BOTTOM,
            value_text(&p.tracks[ti], target, *m),
            FontId::proportional(9.0),
            Color32::from_gray(0x78),
        );
    }
    let colour = match target {
        AutoTarget::Volume => Color32::from_rgb(0x6c, 0xd0, 0x5a),
        AutoTarget::Pan => Color32::from_rgb(0x5a, 0xa8, 0xf0),
        AutoTarget::Fx { .. } | AutoTarget::Send { .. } | AutoTarget::Instrument { .. } => {
            Color32::from_rgb(0xe6, 0x9a, 0x2e)
        }
        AutoTarget::Position { .. } => Color32::from_rgb(0x50, 0xd2, 0xc8),
    };
    let points = p.tracks[ti].auto.lane(target).to_vec();
    let place = |(x, y): (f32, f32)| pos2(x, y);
    let to_pos = |beat: f64, value: f32| place(plot.pos(beat, value));
    if !points.is_empty() {
        let line = plot.line(&points).into_iter().map(place).collect();
        g.add(Shape::line(line, Stroke::new(1.6, colour)));
        for i in 0..points.len().saturating_sub(1) {
            if points[i].value == points[i + 1].value {
                continue;
            }
            if points[i].handles.is_some() {
                let held = match ed.drag {
                    Some(Drag::Bezier(k, which)) if k == i => Some(which),
                    _ => None,
                };
                let (a, b) = (&points[i], &points[i + 1]);
                crate::automation_bezier::draw(&g, a, b, &to_pos, colour, held);
                continue;
            }
            let Some(c) = plot.handle(&points, i).map(place) else {
                continue;
            };
            if !rect.expand(4.0).contains(c) {
                continue;
            }
            let r = 3.5;
            let diamond = vec![
                c + vec2(0.0, -r),
                c + vec2(r, 0.0),
                c + vec2(0.0, r),
                c + vec2(-r, 0.0),
            ];
            let bent = points[i].curve != 0.0;
            g.add(Shape::convex_polygon(
                diamond,
                if bent || ed.drag == Some(Drag::Curve(i)) {
                    colour
                } else {
                    Color32::from_gray(0x24)
                },
                Stroke::new(1.0, colour),
            ));
        }
        for (i, a) in points.iter().enumerate() {
            let c = to_pos(a.beat, a.value);
            if !rect.expand(4.0).contains(c) {
                continue;
            }
            g.circle_filled(
                c,
                4.0,
                if ed.drag == Some(Drag::Point(i)) {
                    Color32::WHITE
                } else {
                    colour
                },
            );
            g.circle_stroke(c, 4.0, Stroke::new(1.0, Color32::from_gray(0x10)));
        }
    } else {
        g.text(
            rect.center(),
            Align2::CENTER_CENTER,
            tr("Click to add a point"),
            FontId::proportional(12.0),
            Color32::from_gray(0x78),
        );
    }
    // The playhead.
    let x = rect.left() + ((p.position_beats - from) / span) as f32 * rect.width();
    if x >= rect.left() && x <= rect.right() {
        g.line_segment(
            [pos2(x, rect.top()), pos2(x, rect.bottom())],
            Stroke::new(1.0, crate::tracks_area::PLAYHEAD_LINE),
        );
    }
    g.rect_stroke(
        rect,
        3.0,
        Stroke::new(1.0, Color32::from_gray(0x10)),
        StrokeKind::Inside,
    );

    // Editing.
    let at = |pos: egui::Pos2| (pos.x, pos.y);
    let shift = ui.input(|i| i.modifiers.shift);
    if resp.drag_started() {
        // What was grabbed is under where the button went down: by the time a drag starts
        // the pointer has moved off it.
        let origin = ui.input(|i| i.pointer.press_origin());
        ed.drag = origin
            .or_else(|| resp.interact_pointer_pos())
            .and_then(|pos| plot.press(p, ti, at(pos), shift));
    }
    if let (Some(drag), Some(pos), true) = (ed.drag, resp.interact_pointer_pos(), resp.dragged()) {
        plot.drag(p, ti, drag, at(pos));
    }
    if resp.drag_stopped() {
        ed.drag = None;
    }
    if resp.clicked() {
        if let Some(pos) = resp.interact_pointer_pos() {
            plot.click(p, ti, at(pos));
        }
    }
    if resp.secondary_clicked() || resp.double_clicked() {
        if let Some(pos) = resp.interact_pointer_pos() {
            plot.remove(p, ti, at(pos));
        }
    }
    p.tracks[ti].auto.prune();
    // Hover: the value under the pointer.
    if let Some(pos) = resp.hover_pos() {
        if let Some(text) = plot.hint(p, ti, at(pos)) {
            resp.on_hover_text(text);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::AutoPoint;
    use egui::Rect;
    use prowave_engine::FxKind;

    fn project() -> Project {
        let mut p = Project::empty();
        p.tracks[0].auto.mode = AutoMode::Touch;
        p
    }

    #[test]
    fn a_shift_drag_on_a_diamond_gives_the_stretch_two_handles() {
        let mut p = project();
        p.tracks[0].auto.volume = vec![AutoPoint::new(0.0, -20.0), AutoPoint::new(8.0, 0.0)];
        let mut ed = AutoEditor {
            track: Some(0),
            from: 0.0,
            span: 8.0,
            drag: None,
        };
        let mut h = crate::ui_test::Harness::new(400.0, 300.0);
        // The canvas starts at the window's top left; find it from what it draws.
        let rect = std::cell::Cell::new(Rect::NOTHING);
        let draw = |ui: &mut Ui, p: &mut Project, ed: &mut AutoEditor| {
            let size = vec2(ui.available_width().max(200.0), CANVAS_H);
            rect.set(Rect::from_min_size(ui.cursor().min, size));
            canvas(ui, p, ed, 0, AutoTarget::Volume);
        };
        h.settle(|ui| draw(ui, &mut p, &mut ed));
        let rect = rect.get();
        let plot = Plot {
            left: rect.left(),
            top: rect.top(),
            width: rect.width(),
            height: rect.height(),
            from: 0.0,
            span: 8.0,
            target: AutoTarget::Volume,
        };
        let (x, y) = plot.pos(4.0, -10.0);
        let at = pos2(x, y);
        h.modifiers = egui::Modifiers::SHIFT;
        let up = at + vec2(0.0, -30.0);
        h.drag(
            &[at, at + vec2(0.0, -15.0), up],
            egui::PointerButton::Primary,
            |ui| draw(ui, &mut p, &mut ed),
        );
        let first = p.tracks[0].auto.volume[0];
        let handles = first.handles.expect("two handles");
        assert_eq!(first.curve, 0.0);
        assert!(handles.y1 > 0.34, "the dragged handle went up: {handles:?}");
    }

    #[test]
    fn a_send_lane_moves_the_send_knob_like_the_other_controls() {
        let mut p = project();
        let target = AutoTarget::Send { slot: 0 };
        p.tracks[0].sends = vec![crate::model::SendSlot {
            bus: Some(3),
            level: 0.2,
            pre: false,
            tap: Default::default(),
        }];
        assert_eq!(current(&p.tracks[0], target), 0.2);
        moved(&mut p.tracks[0], target, 0.7);
        assert_eq!(p.tracks[0].sends[0].level, 0.7);
        assert_eq!(value_text(&p.tracks[0], target, 0.7), "70 %");
        assert_eq!(lane_label(&p.tracks[0], target), "Send 1");
        p.tracks[0].auto.mode = AutoMode::Read;
        p.tracks[0].auto.set_point(target, 0.0, 0.9);
        assert_eq!(shown_value(&p.tracks[0], target, 1.0), 0.9);
        assert!(!editable(&p.tracks[0], target), "the lane plays it");
        // A send slot that was taken away has no lane name.
        p.tracks[0].sends.clear();
        assert_eq!(lane_label(&p.tracks[0], target), "?");
    }

    #[test]
    fn touch_writes_while_held_and_returns_to_the_lane() {
        let mut p = project();
        p.tracks[0].auto.set_point(AutoTarget::Volume, 0.0, -6.0);
        p.tracks[0].auto.set_point(AutoTarget::Volume, 100.0, -6.0);
        p.playing = true;
        p.position_beats = 8.0;
        // Nothing held: the strip plays the lane and tick writes nothing.
        tick(&mut p);
        assert_eq!(p.tracks[0].auto.volume.len(), 2);
        assert_eq!(shown_value(&p.tracks[0], AutoTarget::Volume, 8.0), -6.0);
        // The fader is touched and pulled down while playing.
        moved(&mut p.tracks[0], AutoTarget::Volume, -20.0);
        assert_eq!(p.tracks[0].auto.held, Some(AutoTarget::Volume));
        for k in 0..8 {
            p.position_beats = 8.0 + k as f64 * 0.25;
            tick(&mut p);
        }
        released(&mut p.tracks[0], AutoTarget::Volume, p.position_beats, true);
        assert_eq!(p.tracks[0].auto.held, None);
        let written: Vec<_> = p.tracks[0]
            .auto
            .volume
            .iter()
            .filter(|pt| (8.0..=10.0).contains(&pt.beat))
            .collect();
        assert!(written.len() >= 8 && written.iter().all(|pt| pt.value == -20.0));
        // Before and after the written stretch the old lane remains.
        assert_eq!(p.tracks[0].auto.volume[0], AutoPoint::new(0.0, -6.0));
        assert_eq!(
            p.tracks[0].auto.volume.last().copied(),
            Some(AutoPoint::new(100.0, -6.0))
        );
        // The lane plays again once the control is let go: it climbs back to the old value.
        assert_eq!(shown_value(&p.tracks[0], AutoTarget::Volume, 100.0), -6.0);
        assert!(shown_value(&p.tracks[0], AutoTarget::Volume, 50.0) < -6.0);
    }

    #[test]
    fn write_overwrites_the_passed_stretch_and_latch_stops_with_playback() {
        let mut p = project();
        p.tracks[0].auto.mode = AutoMode::Write;
        p.tracks[0].auto.set_point(AutoTarget::Volume, 4.5, 0.0);
        p.tracks[0].volume_db = -12.0;
        p.playing = true;
        for k in 0..12 {
            p.position_beats = 4.0 + k as f64 * 0.25;
            tick(&mut p);
        }
        // The old point at 4.5 lies inside the written stretch and is gone.
        assert!(p.tracks[0].auto.volume.iter().all(|pt| pt.value == -12.0));
        assert!(p.tracks[0].auto.volume.len() >= 6);
        // Write mode is not played back, so the fader shows its own value.
        assert_eq!(shown_value(&p.tracks[0], AutoTarget::Volume, 5.0), -12.0);
        // Latch: held after a touch, still writing after the release, cleared by stop.
        set_mode(&mut p.tracks[0], AutoMode::Latch, 6.0);
        moved(&mut p.tracks[0], AutoTarget::Pan, 0.5);
        released(&mut p.tracks[0], AutoTarget::Pan, 6.0, true);
        assert_eq!(p.tracks[0].auto.held, Some(AutoTarget::Pan));
        p.position_beats = 6.0;
        tick(&mut p);
        assert!(!p.tracks[0].auto.pan.is_empty());
        p.playing = false;
        tick(&mut p);
        assert_eq!(p.tracks[0].auto.held, None);
    }

    #[test]
    fn leaving_read_keeps_the_value_and_read_locks_the_control() {
        let mut p = project();
        let t = &mut p.tracks[0];
        t.auto.mode = AutoMode::Read;
        assert!(editable(t, AutoTarget::Volume), "no lane yet: free");
        t.auto.set_point(AutoTarget::Volume, 0.0, -9.0);
        assert!(!editable(t, AutoTarget::Volume));
        assert!(editable(t, AutoTarget::Pan));
        set_mode(t, AutoMode::Off, 3.0);
        assert_eq!(t.volume_db, -9.0);
        assert!(editable(t, AutoTarget::Volume));
        assert_eq!(shown_value(t, AutoTarget::Volume, 3.0), -9.0);
    }

    #[test]
    fn points_stay_sorted_in_range_and_bounded() {
        let mut a = crate::model::Automation::default();
        a.set_point(AutoTarget::Volume, 4.0, 3.0);
        a.set_point(AutoTarget::Volume, 2.0, -500.0);
        a.set_point(AutoTarget::Volume, 4.0, -3.0);
        a.set_point(AutoTarget::Volume, f64::NAN, 0.0);
        a.set_point(AutoTarget::Pan, 1.0, 7.0);
        assert_eq!(
            a.volume,
            [AutoPoint::new(2.0, -60.0), AutoPoint::new(4.0, -3.0)]
        );
        assert_eq!(a.pan, [AutoPoint::new(1.0, 1.0)]);
        let t = Project::empty().tracks.remove(0);
        assert_eq!(value_text(&t, AutoTarget::Pan, 0.0), "C");
        assert_eq!(value_text(&t, AutoTarget::Pan, -0.5), "L 32");
        assert_eq!(value_text(&t, AutoTarget::Volume, -3.25), "-3.2 dB");
        for target in [AutoTarget::Volume, AutoTarget::Pan] {
            let (lo, hi) = crate::model::Automation::range(target);
            assert!((value_of(target, frac_of(target, lo)) - lo).abs() < 0.5);
            assert!((value_of(target, frac_of(target, hi)) - hi).abs() < 0.5);
        }
    }

    #[test]
    fn effect_parameters_are_written_played_and_follow_their_effects() {
        let mut p = project();
        let t = &mut p.tracks[0];
        t.inserts = vec![
            crate::model::Insert::new(FxKind::Compressor),
            crate::model::Insert::new(FxKind::ChannelEq),
        ];
        let thr = AutoTarget::Fx { slot: 0, param: 0 };
        // Touch the Threshold slider while playing: its value is written as a position.
        p.playing = true;
        p.position_beats = 2.0;
        moved(&mut p.tracks[0], thr, -30.0);
        assert_eq!(p.tracks[0].auto.held, Some(thr));
        assert_eq!(p.tracks[0].inserts[0].params[0], -30.0);
        tick(&mut p);
        released(&mut p.tracks[0], thr, 2.5, true);
        let lane = p.tracks[0].auto.lane(thr).to_vec();
        assert!(!lane.is_empty());
        // -30 dB in -60..0 is half way.
        assert!((lane[0].value - 0.5).abs() < 1e-5, "{}", lane[0].value);
        assert_eq!(p.tracks[0].auto.fx.len(), 1);
        // Played back: the slider shows the lane's value in dB.
        p.tracks[0].auto.mode = AutoMode::Read;
        let v = shown_value(&p.tracks[0], thr, 3.0);
        assert!((natural(&p.tracks[0], thr, v) + 30.0).abs() < 1e-3);
        assert_eq!(value_text(&p.tracks[0], thr, v), "-30.0 dB");
        assert_eq!(lane_label(&p.tracks[0], thr), "Compressor · Threshold");
        assert!(!editable(&p.tracks[0], thr));
        // Leaving Read keeps the value the lane had.
        p.tracks[0].inserts[0].params[0] = -10.0;
        set_mode(&mut p.tracks[0], AutoMode::Off, 3.0);
        assert!((p.tracks[0].inserts[0].params[0] + 30.0).abs() < 1e-3);
        // Effects that move or go take their lanes with them.
        p.tracks[0]
            .auto
            .set_point(AutoTarget::Fx { slot: 1, param: 1 }, 1.0, 0.8);
        p.tracks[0].auto.insert_swapped(0, 1);
        assert!(!p.tracks[0]
            .auto
            .lane(AutoTarget::Fx { slot: 1, param: 0 })
            .is_empty());
        assert!(!p.tracks[0]
            .auto
            .lane(AutoTarget::Fx { slot: 0, param: 1 })
            .is_empty());
        p.tracks[0].auto.insert_removed(0);
        assert_eq!(p.tracks[0].auto.fx.len(), 1);
        assert_eq!(p.tracks[0].auto.fx[0].slot, 0, "the later effect moved up");
        p.tracks[0].auto.insert_replaced(0);
        assert!(p.tracks[0].auto.fx.is_empty());
        // A lane of an effect that is not there has no name and does not break anything.
        let gone = AutoTarget::Fx { slot: 9, param: 0 };
        assert_eq!(lane_label(&p.tracks[0], gone), "?");
        moved(&mut p.tracks[0], gone, 1.0);
        assert_eq!(current(&p.tracks[0], gone), 0.0);
    }

    #[test]
    fn the_editor_opens_draws_edits_and_bends_a_lane() {
        let mut p = Project::empty();
        let mut s = UiState::new();
        s.mixer.auto_editor.track = Some(0);
        let mut h = crate::ui_test::Harness::new(900.0, 600.0);
        for _ in 0..3 {
            h.frame(vec![], |ui| show(ui.ctx(), &mut p, &mut s));
        }
        assert!(s.mixer.auto_editor.span >= 8.0, "a range was chosen");
        p.tracks[0].auto.set_point(AutoTarget::Volume, 2.0, -6.0);
        p.tracks[0].auto.set_point(AutoTarget::Volume, 6.0, -30.0);
        p.tracks[0].auto.volume[0].curve = 0.6;
        // An effect lane shows too.
        p.tracks[0].inserts = vec![crate::model::Insert::new(FxKind::Limiter)];
        p.tracks[0].auto.shown = AutoTarget::Fx { slot: 0, param: 1 };
        let fx = p.tracks[0].auto.shown;
        p.tracks[0].auto.set_point(fx, 1.0, 0.3);
        p.tracks[0].auto.set_point(fx, 4.0, 0.9);
        for _ in 0..3 {
            h.frame(vec![], |ui| show(ui.ctx(), &mut p, &mut s));
        }
        assert_eq!(p.tracks[0].auto.volume.len(), 2);
        assert_eq!(p.tracks[0].auto.volume[0].curve, 0.6);
        // The effect goes away: the editor falls back to the fader.
        p.tracks[0].inserts.clear();
        for _ in 0..2 {
            h.frame(vec![], |ui| show(ui.ctx(), &mut p, &mut s));
        }
        assert_eq!(p.tracks[0].auto.shown, AutoTarget::Volume);
        // A track that goes away closes the editor.
        p.tracks.clear();
        h.frame(vec![], |ui| show(ui.ctx(), &mut p, &mut s));
        assert!(s.mixer.auto_editor.track.is_none());
    }
}
