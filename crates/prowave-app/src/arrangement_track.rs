//! The interface of [`prowave_studio::arrangement_track`].
pub(crate) use prowave_studio::arrangement_track::*;

use crate::arrangement as arr;
use crate::chord_track::take_delete;
use crate::egui_edge::ToColor32;
use crate::i18n::tr;
use crate::model::{Project, MARKER_COLORS};
use crate::widgets::context_menu;
use crate::UiState;
use egui::{pos2, vec2, Align2, Color32, FontId, Rect, Sense, Stroke, Ui};

/// Height of the Arrangement track, in points.
pub const HEIGHT: f32 = 24.0;

const BG: Color32 = Color32::from_rgb(0x26, 0x26, 0x26);
const HEADER_BG: Color32 = Color32::from_rgb(0x3a, 0x3a, 0x3a);

/// Draws the Arrangement track's `header` and `lane` and handles its editing. `bar_of` gives
/// the bar (counted from 0, with its fraction) under a position, `x_of_bar` the reverse.
pub fn show(
    ui: &mut Ui,
    p: &mut Project,
    s: &mut UiState,
    header: Rect,
    lane: Rect,
    x_of_bar: impl Fn(f64) -> f32,
    bar_of: impl Fn(f32) -> f64,
) {
    let st = &mut s.arrangement;
    st.prune(p);
    let mut action = None;

    // ---- header
    let gh = ui.painter_at(header);
    gh.rect_filled(header, 0.0, HEADER_BG);
    gh.line_segment(
        [header.left_bottom(), header.right_bottom()],
        Stroke::new(1.0, Color32::from_gray(0x22)),
    );
    gh.text(
        pos2(header.left() + 12.0, header.center().y),
        Align2::LEFT_CENTER,
        tr("Arrangement"),
        FontId::proportional(13.0),
        Color32::from_gray(0xdc),
    );
    if header.width() > 80.0 {
        let plus = Rect::from_center_size(
            pos2(header.right() - 18.0, header.center().y),
            vec2(18.0, 16.0),
        );
        let resp = ui
            .interact(
                plus,
                egui::Id::unique("arrangement_track_add"),
                Sense::click(),
            )
            .on_hover_text(tr("Add Section"));
        if resp.hovered() {
            gh.rect_filled(plus, 3.0, Color32::from_gray(0x66));
        }
        gh.text(
            plus.center(),
            Align2::CENTER_CENTER,
            "+",
            FontId::proportional(15.0),
            Color32::from_gray(0xdc),
        );
        if resp.clicked() {
            st.add(p, None);
        }
    }

    // ---- lane
    let g = ui.painter_at(lane);
    g.rect_filled(lane, 0.0, BG);
    let empty = ui.interact(
        lane,
        egui::Id::unique("arrangement_track_lane"),
        Sense::click(),
    );
    if empty.clicked() {
        st.selected = None;
    }
    if empty.double_clicked() {
        if let Some(pt) = empty.interact_pointer_pos() {
            st.add(p, Some(bar_of(pt.x).floor().max(0.0) as u32));
        }
    }

    for i in 0..p.arrangement.len() {
        let sec = p.arrangement[i].clone();
        let x0 = x_of_bar(f64::from(sec.start_bar));
        let x1 = x_of_bar(f64::from(sec.end_bar()));
        if x1 < lane.left() || x0 > lane.right() {
            continue;
        }
        let block = Rect::from_min_max(
            pos2(x0 + 0.5, lane.top() + 2.0),
            pos2(x1 - 0.5, lane.bottom() - 2.0),
        );
        let resp = ui.interact(
            block.intersect(lane),
            egui::Id::unique(("section", i)),
            Sense::click_and_drag(),
        );
        if resp.hover_pos().is_some_and(|pt| on_edge(x0, x1, pt.x)) {
            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
        }
        if resp.clicked() || resp.drag_started() {
            st.selected = Some(i);
        }
        if resp.double_clicked() {
            action = Some(Action::Rename(i));
        }
        if resp.drag_started() {
            if let Some(pt) = ui
                .input(|i| i.pointer.press_origin())
                .or(resp.interact_pointer_pos())
            {
                st.drag_begins(p, i, bar_of(pt.x), on_edge(x0, x1, pt.x));
            }
        }
        context_menu(&resp, |ui| {
            if ui.button(tr("Rename Section…")).clicked() {
                action = Some(Action::Rename(i));
                ui.close();
            }
            ui.separator();
            for name in names() {
                if ui.selectable_label(sec.name == name, name).clicked() {
                    action = Some(Action::Name(i, name));
                    ui.close();
                }
            }
            ui.separator();
            ui.horizontal(|ui| {
                for color in MARKER_COLORS {
                    let (r, swatch) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::click());
                    ui.painter()
                        .rect_filled(r.shrink(1.0), 3.0, color.color32());
                    if swatch.clicked() {
                        action = Some(Action::Color(i, color));
                        ui.close();
                    }
                }
            });
            ui.separator();
            if ui.button(tr("Duplicate Section")).clicked() {
                action = Some(Action::Duplicate(i));
                ui.close();
            }
            if ui
                .add_enabled(
                    arr::has_regions(p, i),
                    egui::Button::new(tr("Clear Section")),
                )
                .clicked()
            {
                action = Some(Action::Clear(i));
                ui.close();
            }
            if ui.button(tr("Delete Section")).clicked() {
                action = Some(Action::Delete(i));
                ui.close();
            }
        });
        let selected = st.selected == Some(i);
        g.rect_filled(
            block,
            3.0,
            sec.color
                .color32()
                .gamma_multiply(if selected { 1.0 } else { 0.7 }),
        );
        if selected {
            g.rect_stroke(
                block,
                3.0,
                Stroke::new(1.5, Color32::WHITE),
                egui::StrokeKind::Inside,
            );
        }
        g.with_clip_rect(block.shrink(1.0).intersect(lane)).text(
            pos2(x0.max(lane.left()) + 6.0, block.center().y),
            Align2::LEFT_CENTER,
            &sec.name,
            FontId::proportional(12.0),
            Color32::WHITE,
        );
    }

    // ---- dragging
    if let Some(d) = st.drag {
        let down = ui.input(|i| i.pointer.primary_down());
        let pos = ui.input(|i| i.pointer.interact_pos());
        let copy = ui.input(|i| i.modifiers.alt);
        let mut drop = None;
        if let Some(pt) = pos.filter(|_| d.section < p.arrangement.len()) {
            drop = st.drag_to(p, bar_of(pt.x), copy);
            if !d.resize {
                match drop {
                    Some(Drop::Swap(j)) => {
                        let t = &p.arrangement[j];
                        let over = Rect::from_min_max(
                            pos2(x_of_bar(f64::from(t.start_bar)), lane.top() + 1.0),
                            pos2(x_of_bar(f64::from(t.end_bar())), lane.bottom() - 1.0),
                        );
                        g.rect_stroke(
                            over,
                            3.0,
                            Stroke::new(2.0, Color32::YELLOW),
                            egui::StrokeKind::Inside,
                        );
                    }
                    Some(Drop::Move(to) | Drop::Copy(to)) => {
                        let x = x_of_bar(f64::from(to));
                        g.line_segment(
                            [pos2(x, lane.top()), pos2(x, lane.bottom())],
                            Stroke::new(2.0, Color32::YELLOW),
                        );
                    }
                    None => {}
                }
                ui.ctx().set_cursor_icon(if copy {
                    egui::CursorIcon::Copy
                } else {
                    egui::CursorIcon::Grabbing
                });
            }
        }
        if !down {
            st.drag_ends(p, drop);
        }
    }

    // ---- Delete: the regions first, then the section
    if ui.input(|i| i.pointer.any_pressed())
        && !ui
            .input(|i| i.pointer.interact_pos())
            .is_some_and(|pt| lane.contains(pt) || header.contains(pt))
    {
        st.selected = None;
    }
    if let Some(action) = action {
        st.run(p, &mut s.tracks, action);
    }
    if st.selected.is_some() && !ui.ctx().egui_wants_keyboard_input() && take_delete(ui) {
        st.delete_key(p, &mut s.tracks);
    }

    let x = x_of_bar(p.beats_to_bar(p.position_beats));
    if x >= lane.left() && x <= lane.right() {
        g.line_segment(
            [pos2(x, lane.top()), pos2(x, lane.bottom())],
            Stroke::new(1.0, Color32::WHITE),
        );
    }
    g.line_segment(
        [lane.left_bottom(), lane.right_bottom()],
        Stroke::new(1.0, Color32::from_gray(0x1a)),
    );
}

/// The window that renames a section.
pub(crate) fn rename_window(ctx: &egui::Context, p: &mut Project, s: &mut UiState) {
    let st = &mut s.arrangement;
    let Some((i, text)) = st.renaming.as_mut() else {
        return;
    };
    let i = *i;
    if i >= p.arrangement.len() {
        st.renaming = None;
        return;
    }
    let mut open = true;
    let mut done = None;
    egui::Window::new(tr("Rename Section"))
        .id(egui::Id::unique("section_rename"))
        .open(&mut open)
        .resizable(false)
        .collapsible(false)
        .pivot(Align2::CENTER_CENTER)
        .default_pos(ctx.content_rect().center())
        .show(ctx, |ui| {
            let field = ui.add(
                egui::TextEdit::singleline(text)
                    .desired_width(180.0)
                    .char_limit(64),
            );
            if ui.memory(|m| m.focused().is_none()) {
                field.request_focus();
            }
            ui.horizontal(|ui| {
                if ui.button(tr("Cancel")).clicked()
                    || ui.input(|i| i.key_pressed(egui::Key::Escape))
                {
                    done = Some(false);
                }
                if ui.button(tr("OK")).clicked() || ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    done = Some(true);
                }
            });
        });
    if done == Some(true) {
        let name = text.clone();
        st.take_name(p, &name);
    }
    if done.is_some() || !open {
        st.renaming = None;
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests;
