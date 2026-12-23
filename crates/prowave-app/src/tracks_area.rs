//! The interface of [`prowave_studio::tracks_area`].
pub(crate) use prowave_studio::tracks_area::*;

use crate::drag_feedback::{drag_feedback, pan_text, volume_text};
use crate::i18n::{tr, trf};
use crate::model::{HeaderPart, Project, Region, Track, TrackKind, STACK_COLOR};
use crate::native_popup::Item;
use crate::note_lines::draw_note_lines;
use crate::ruler_marks::{ruler_marks, MarkLevel, BAR_FONT, BEAT_FONT, DIVISION_FONT};
use crate::track_icons::{draw_icon, track_icon};
#[cfg(test)]
use crate::waker::Waker;
use crate::widgets::{
    context_click, context_menu, menu_title, popup_button, stroke, BLUE, BTN_BG, TEXT, TEXT_DIM,
};
use crate::{egui_edge::ToColor32, Bottom, UiState};
use egui::{
    pos2, vec2, Align2, Color32, CornerRadius, FontId, Frame, Margin, Painter, Pos2, Rect, Sense,
    Shape, Stroke, StrokeKind, Ui,
};

const TOOLBAR_H: f32 = 30.0;
const RULER_H: f32 = 26.0;
const HEADER_W: f32 = 340.0;
const NUM_W: f32 = 24.0;
/// How far each folder nesting level moves a track header's contents to the right.
const INDENT_W: f32 = 14.0;

const TOOLBAR_BG: Color32 = Color32::from_rgb(0x3c, 0x3c, 0x3c);
const HEADER_BG: Color32 = Color32::from_rgb(0x41, 0x41, 0x41);
const HEADER_SEL: Color32 = Color32::from_rgb(0x58, 0x58, 0x58);
const LANE_BG: Color32 = Color32::from_rgb(0x2a, 0x2a, 0x2a);
const LANE_SEL: Color32 = Color32::from_rgb(0x30, 0x30, 0x30);
/// The band over a track stack's tracks in its parent's lane: purple-grey.
const STACK_BAND: Color32 = Color32::from_rgb(0x5d, 0x52, 0x6e);
const RULER_BG: Color32 = Color32::from_rgb(0x38, 0x38, 0x38);
const CYCLE: Color32 = Color32::from_rgb(0xd4, 0x9e, 0x2a);
const MUTE_ON: Color32 = Color32::from_rgb(0x3b, 0x8c, 0xe6);
const SOLO_ON: Color32 = Color32::from_rgb(0xe6, 0xc2, 0x2e);
const REC_ON: Color32 = Color32::from_rgb(0xe0, 0x3a, 0x30);
const MON_ON: Color32 = Color32::from_rgb(0xe8, 0x8a, 0x2c);

/// Logic's tool menu: its width and the height of a row, in points.
const TOOL_MENU_W: f32 = 240.0;
const TOOL_ROW_H: f32 = 24.0;
const TOOL_MENU_BG: Color32 = Color32::from_rgb(0x2b, 0x2b, 0x2d);
/// The row under the pointer, and the text on it.
const TOOL_ROW_LIT: Color32 = Color32::from_rgb(20, 70, 190);
const TOOL_ROW_TEXT: Color32 = Color32::from_rgb(0xd2, 0xd2, 0xd2);

pub(crate) use prowave_studio::mixer::edit::silenced_by_solo;

/// The outline of a selected region.
const SELECTED_EDGE: Color32 = Color32::from_rgb(176, 200, 72);

/// The ruler over a selected region is gold.
const RULER_SELECTION: Color32 = Color32::from_rgb(169, 126, 25);
const RULER_SELECTION_EDGE: Color32 = Color32::from_rgb(95, 69, 20);

/// Logic's playhead is yellow: a pale yellow line and a yellow head.
pub(crate) const PLAYHEAD_LINE: Color32 = Color32::from_rgb(214, 196, 112);
pub(crate) const PLAYHEAD_HEAD: Color32 = Color32::from_rgb(240, 206, 84);
pub(crate) const PLAYHEAD_EDGE: Color32 = Color32::from_rgb(146, 118, 30);
/// While recording the playhead turns red.
const PLAYHEAD_LINE_REC: Color32 = Color32::from_rgb(176, 42, 38);
const PLAYHEAD_HEAD_REC: Color32 = Color32::from_rgb(206, 32, 26);
const PLAYHEAD_EDGE_REC: Color32 = Color32::from_rgb(112, 16, 14);

/// The playhead's line, head and outline colours.
pub(crate) fn playhead_colors(recording: bool) -> (Color32, Color32, Color32) {
    if recording {
        (PLAYHEAD_LINE_REC, PLAYHEAD_HEAD_REC, PLAYHEAD_EDGE_REC)
    } else {
        (PLAYHEAD_LINE, PLAYHEAD_HEAD, PLAYHEAD_EDGE)
    }
}

/// Half the width of the playhead head's grab zone in the ruler.
const PLAYHEAD_GRAB: f32 = 8.0;

/// Half the height of the grab zone on a track's lower edge.
const RESIZE_GRIP: f32 = 3.0;

fn id(key: impl std::hash::Hash + std::fmt::Debug) -> egui::Id {
    egui::Id::unique(("tracks_area", key))
}

// ------------------------------------------------------------------ small widgets

fn icon_button(
    ui: &Ui,
    g: &Painter,
    rect: Rect,
    key: &str,
    on: bool,
    draw: impl FnOnce(&Painter, Rect, Color32),
) -> egui::Response {
    let resp = ui.interact(rect, id(("icon", key)), Sense::click());
    if on {
        g.rect_filled(rect, 4.0, BLUE);
    } else if resp.hovered() {
        g.rect_filled(rect, 4.0, Color32::from_white_alpha(14));
    }
    draw(g, rect, if on { Color32::WHITE } else { TEXT });
    resp
}

/// Horizontal mini slider; returns the new 0..1 value.
fn mini_slider(ui: &Ui, g: &Painter, rect: Rect, key: &str, value: f32) -> f32 {
    let resp = ui.interact(
        rect.expand2(vec2(4.0, 6.0)),
        id(("slider", key)),
        Sense::click_and_drag(),
    );
    let mut v = value;
    if let Some(p) = resp.interact_pointer_pos() {
        v = ((p.x - rect.left()) / rect.width()).clamp(0.0, 1.0);
    }
    let cy = rect.center().y;
    g.line_segment(
        [pos2(rect.left(), cy), pos2(rect.right(), cy)],
        Stroke::new(2.0, Color32::from_gray(0x22)),
    );
    g.circle_filled(
        pos2(rect.left() + rect.width() * v, cy),
        5.5,
        Color32::from_gray(0xc8),
    );
    v
}

fn header_button_bg(selected_row: bool) -> Color32 {
    if selected_row {
        Color32::from_gray(0x72)
    } else {
        Color32::from_gray(0x5a)
    }
}

#[allow(clippy::too_many_arguments)]
fn header_button(
    ui: &Ui,
    g: &Painter,
    rect: Rect,
    key: (usize, &str),
    label: &str,
    on: bool,
    on_col: Color32,
    selected_row: bool,
) -> bool {
    let resp = ui.interact(rect, id(("hdrbtn", key)), Sense::click());
    if let Some(text) = crate::tooltips::button_tip(label) {
        resp.clone().on_hover_text(crate::i18n::tr(text));
    }
    g.rect_filled(
        rect,
        3.0,
        if on {
            on_col
        } else {
            header_button_bg(selected_row)
        },
    );
    let txt = if on && on_col == SOLO_ON {
        Color32::BLACK
    } else {
        Color32::from_gray(0xe8)
    };
    g.text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        FontId::proportional(10.5),
        txt,
    );
    resp.clicked()
}

// ------------------------------------------------------------------ toolbar icons

fn draw_grid_icon(g: &Painter, r: Rect, c: Color32) {
    for (dx, dy) in [(-3.5, -3.5), (3.5, -3.5), (-3.5, 3.5), (3.5, 3.5)] {
        g.rect_filled(
            Rect::from_center_size(r.center() + vec2(dx, dy), vec2(5.0, 5.0)),
            1.0,
            c,
        );
    }
}

fn draw_list_icon(g: &Painter, r: Rect, c: Color32) {
    for i in -1..=1 {
        let y = r.center().y + i as f32 * 4.0;
        g.rect_filled(
            Rect::from_center_size(pos2(r.center().x, y), vec2(13.0, 2.4)),
            1.0,
            c,
        );
    }
}

fn draw_curve_icon(g: &Painter, r: Rect, c: Color32) {
    let p = r.center();
    let pts: Vec<Pos2> = (0..=12)
        .map(|i| {
            let t = i as f32 / 12.0;
            p + vec2(-7.0 + 14.0 * t, 5.0 - 10.0 * (t * t * (3.0 - 2.0 * t)))
        })
        .collect();
    g.add(Shape::line(pts, stroke(c)));
    g.circle_filled(p + vec2(-7.0, 5.0), 1.8, c);
    g.circle_filled(p + vec2(7.0, -5.0), 1.8, c);
}

fn draw_flex_icon(g: &Painter, r: Rect, c: Color32) {
    // Hourglass on its side (Flex).
    let p = r.center();
    g.add(Shape::line(
        vec![
            p + vec2(-7.0, -5.0),
            p + vec2(7.0, 5.0),
            p + vec2(7.0, -5.0),
            p + vec2(-7.0, 5.0),
            p + vec2(-7.0, -5.0),
        ],
        stroke(c),
    ));
}

fn draw_catch_icon(g: &Painter, r: Rect, c: Color32) {
    // Playhead with a follow arrow.
    let p = r.center();
    g.line_segment([p + vec2(-4.0, -7.0), p + vec2(-4.0, 7.0)], stroke(c));
    g.add(Shape::convex_polygon(
        vec![
            p + vec2(-8.0, -7.0),
            p + vec2(0.0, -7.0),
            p + vec2(-4.0, -3.0),
        ],
        c,
        Stroke::NONE,
    ));
    g.line_segment([p + vec2(-1.0, 2.0), p + vec2(6.0, 2.0)], stroke(c));
    g.add(Shape::line(
        vec![p + vec2(3.5, -0.5), p + vec2(6.5, 2.0), p + vec2(3.5, 4.5)],
        stroke(c),
    ));
}

/// The icon of `tool`, drawn in the square `rect` (about 14 points) in `c`. Each icon is a few
/// strokes on a grid of about 12 points, simple enough to read at the size of a menu row.
fn draw_tool_icon(g: &Painter, rect: Rect, tool: TrackTool, c: Color32) {
    let at = rect.center();
    let s = stroke(c);
    // A polyline through points given relative to the icon's centre.
    let line = |pts: &[(f32, f32)]| {
        Shape::line(
            pts.iter()
                .map(|&(x, y)| at + vec2(x, y))
                .collect::<Vec<_>>(),
            s,
        )
    };
    let closed = |pts: &[(f32, f32)]| {
        Shape::closed_line(
            pts.iter()
                .map(|&(x, y)| at + vec2(x, y))
                .collect::<Vec<_>>(),
            s,
        )
    };
    match tool {
        TrackTool::Pointer => {
            g.add(closed(&[
                (-4.0, -6.0),
                (-4.0, 4.0),
                (-1.2, 1.6),
                (0.6, 5.6),
                (2.2, 4.9),
                (0.4, 1.0),
                (3.6, 1.0),
            ]));
        }
        TrackTool::Pencil => {
            g.add(closed(&[
                (-3.4, 2.4),
                (2.4, -3.4),
                (4.4, -1.4),
                (-1.4, 4.4),
            ]));
            g.add(line(&[(-3.4, 2.4), (-5.6, 5.6), (-1.4, 4.4)]));
        }
        TrackTool::Eraser => {
            g.add(closed(&[
                (-5.5, 0.5),
                (0.5, -5.5),
                (5.5, -0.5),
                (-0.5, 5.5),
            ]));
            g.add(line(&[(-3.0, 3.0), (3.0, -3.0)]));
        }
        TrackTool::Text => {
            g.add(line(&[(0.0, -6.0), (0.0, 6.0)]));
            g.add(line(&[(-3.0, -6.0), (3.0, -6.0)]));
            g.add(line(&[(-3.0, 6.0), (3.0, 6.0)]));
        }
        TrackTool::Scissors => {
            g.circle_stroke(at + vec2(-3.5, 4.0), 2.2, s);
            g.circle_stroke(at + vec2(3.5, 4.0), 2.2, s);
            g.add(line(&[(-2.0, 1.8), (4.5, -6.0)]));
            g.add(line(&[(2.0, 1.8), (-4.5, -6.0)]));
        }
        TrackTool::Glue => {
            // A tag: a pointed label with a hole near its point.
            g.add(closed(&[
                (-6.0, 0.0),
                (-2.0, -4.5),
                (5.0, -4.5),
                (5.0, 4.5),
                (-2.0, 4.5),
            ]));
            g.circle_stroke(at + vec2(-2.6, 0.0), 1.2, s);
        }
        TrackTool::Solo => {
            g.add(line(&[
                (4.0, -4.0),
                (0.0, -6.0),
                (-4.0, -4.0),
                (-4.0, -2.0),
                (0.0, 0.0),
                (4.0, 2.0),
                (4.0, 4.0),
                (0.0, 6.0),
                (-4.0, 4.0),
            ]));
        }
        TrackTool::Mute => {
            g.add(line(&[
                (-5.0, 6.0),
                (-5.0, -6.0),
                (0.0, 1.0),
                (5.0, -6.0),
                (5.0, 6.0),
            ]));
        }
        TrackTool::Zoom => {
            g.circle_stroke(at + vec2(-1.0, -1.0), 4.3, s);
            g.add(line(&[(2.3, 2.3), (5.8, 5.8)]));
        }
        TrackTool::Fade => {
            g.add(line(&[(-5.0, -5.0), (5.0, 5.0)]));
        }
        TrackTool::AutomationSelect => {
            // A small pointer over an automation curve.
            g.add(closed(&[
                (-6.0, -6.0),
                (-6.0, 2.0),
                (-3.8, 0.2),
                (-2.4, 3.6),
                (-1.2, 3.1),
                (-2.6, -0.2),
                (0.4, -0.2),
            ]));
            g.add(line(&[(0.0, 6.0), (2.5, 2.5), (4.5, 4.0), (6.0, 0.0)]));
        }
        TrackTool::AutomationCurve => {
            g.add(line(&[(-6.0, 5.0), (-2.0, 5.0), (1.0, -2.0), (6.0, -2.0)]));
            g.add(line(&[(2.8, -5.2), (6.0, -2.0), (2.8, 1.2)]));
        }
        TrackTool::Marquee => {
            // A plus sign with gaps in its arms.
            g.add(line(&[(-6.0, 0.0), (-2.0, 0.0)]));
            g.add(line(&[(2.0, 0.0), (6.0, 0.0)]));
            g.add(line(&[(0.0, -6.0), (0.0, -2.0)]));
            g.add(line(&[(0.0, 2.0), (0.0, 6.0)]));
        }
        TrackTool::Flex => {
            // Two brackets with two short lines between them.
            g.add(line(&[
                (-3.0, -6.0),
                (-6.0, -6.0),
                (-6.0, 6.0),
                (-3.0, 6.0),
            ]));
            g.add(line(&[(3.0, -6.0), (6.0, -6.0), (6.0, 6.0), (3.0, 6.0)]));
            g.add(line(&[(-2.0, -2.0), (2.0, -2.0)]));
            g.add(line(&[(-2.0, 2.0), (2.0, 2.0)]));
        }
        TrackTool::Gain => {
            // Waveform bars beside an up and down arrow.
            g.add(line(&[(-5.5, -2.0), (-5.5, 2.0)]));
            g.add(line(&[(-2.5, -4.0), (-2.5, 4.0)]));
            g.add(line(&[(0.5, -2.5), (0.5, 2.5)]));
            g.add(line(&[(4.5, -6.0), (4.5, 6.0)]));
            g.add(line(&[(2.8, -4.3), (4.5, -6.0), (6.2, -4.3)]));
            g.add(line(&[(2.8, 4.3), (4.5, 6.0), (6.2, 4.3)]));
        }
        TrackTool::Slide => {
            // A left and right arrow in a rounded box.
            g.rect_stroke(
                Rect::from_center_size(at, vec2(13.0, 8.0)),
                2.5,
                s,
                StrokeKind::Middle,
            );
            g.add(line(&[(-3.0, 0.0), (3.0, 0.0)]));
            g.add(line(&[(-1.3, -1.6), (-3.0, 0.0), (-1.3, 1.6)]));
            g.add(line(&[(1.3, -1.6), (3.0, 0.0), (1.3, 1.6)]));
        }
        TrackTool::Rotate => {
            // Two small arrows, one each way, in a rounded box.
            g.rect_stroke(
                Rect::from_center_size(at, vec2(13.0, 8.0)),
                2.5,
                s,
                StrokeKind::Middle,
            );
            g.add(line(&[(-3.0, -1.5), (2.5, -1.5)]));
            g.add(line(&[(0.9, -3.0), (2.5, -1.5), (0.9, 0.0)]));
            g.add(line(&[(3.0, 1.5), (-2.5, 1.5)]));
            g.add(line(&[(-0.9, 0.0), (-2.5, 1.5), (-0.9, 3.0)]));
        }
    }
}
fn draw_crosshair(g: &Painter, at: Pos2, c: Color32) {
    g.line_segment([at + vec2(-6.0, 0.0), at + vec2(6.0, 0.0)], stroke(c));
    g.line_segment([at + vec2(0.0, -6.0), at + vec2(0.0, 6.0)], stroke(c));
}

fn draw_zoom_icon(g: &Painter, at: Pos2, c: Color32, vertical: bool) {
    let (a, b) = if vertical {
        (vec2(0.0, -6.0), vec2(0.0, 6.0))
    } else {
        (vec2(-6.0, 0.0), vec2(6.0, 0.0))
    };
    g.line_segment([at + a, at + b], stroke(c));
    let n = if vertical {
        vec2(2.5, 0.0)
    } else {
        vec2(0.0, 2.5)
    };
    let d = if vertical {
        vec2(0.0, 2.5)
    } else {
        vec2(2.5, 0.0)
    };
    g.add(Shape::line(
        vec![at + a + n + d, at + a, at + a - n + d],
        stroke(c),
    ));
    g.add(Shape::line(
        vec![at + b + n - d, at + b, at + b - n - d],
        stroke(c),
    ));
}

// ------------------------------------------------------------------ toolbar

fn toolbar(ui: &Ui, p: &mut Project, s: &mut UiState, bar: Rect, lanes_w: f32) {
    let g = ui.painter_at(bar);
    g.rect_filled(bar, 0.0, TOOLBAR_BG);
    g.line_segment(
        [bar.left_bottom(), bar.right_bottom()],
        Stroke::new(1.0, Color32::from_gray(0x24)),
    );
    let cy = bar.center().y;
    let (can_undo, can_redo) = (s.can_undo, s.can_redo);
    // View > Show Advanced Tools: the automation, Flex, Command-click tool, drag mode and
    // waveform zoom controls.
    let advanced = s.view.advanced_tools;
    let mut undo_pick = None;
    let mut global_tracks = crate::global_tracks::any(s);
    let mut toggle_global_tracks = false;
    let v = &mut s.tracks;

    // Back chevron (dim: no previous view to return to).
    let c = pos2(bar.left() + 16.0, cy);
    g.add(Shape::line(
        vec![c + vec2(3.0, -5.0), c + vec2(-2.0, 0.0), c + vec2(3.0, 5.0)],
        stroke(TEXT_DIM),
    ));

    let mut x = bar.left() + 32.0;
    let sel = v.selected;
    let (edit, w) = menu_title(ui, &g, x, cy, tr("Edit"), id(("menu", "Edit")));
    x += w + 2.0;
    egui::Popup::menu(&edit).show(|ui| {
        ui.set_min_width(260.0);
        crate::widgets::undo_items(ui, can_undo, can_redo, &mut undo_pick);
        ui.separator();
        if ui
            .add_enabled(sel.is_some(), egui::Button::new(tr("Cut")))
            .clicked()
        {
            crate::region_edit::cut_selected(p, v, &mut s.region_clip);
            ui.close();
        }
        if ui
            .add_enabled(sel.is_some(), egui::Button::new(tr("Copy")))
            .clicked()
        {
            crate::region_edit::copy_selected(p, v, &mut s.region_clip);
            ui.close();
        }
        if ui
            .add_enabled(
                crate::region_edit::can_paste(p, &s.region_clip),
                egui::Button::new(tr("Paste")),
            )
            .clicked()
        {
            crate::region_edit::paste_at_playhead(p, v, &s.region_clip);
            ui.close();
        }
        if ui
            .add_enabled(
                sel.is_some(),
                egui::Button::new(tr("Delete"))
                    .shortcut_text(crate::keys::hint(ui.ctx(), "Delete")),
            )
            .clicked()
        {
            delete_selected(p, v);
            ui.close();
        }
        ui.separator();
        if ui
            .add_enabled(
                p.tracks.iter().any(|t| !t.regions.is_empty()),
                egui::Button::new(tr("Select All")),
            )
            .clicked()
        {
            v.select_all(p);
            ui.close();
        }
        if ui
            .add_enabled(
                crate::region_edit::can_split(p, v),
                egui::Button::new(tr("Split Regions at Playhead")),
            )
            .clicked()
        {
            crate::region_edit::split_at_playhead(p, v);
            ui.close();
        }
        if ui
            .add_enabled(
                crate::region_edit::can_join(p, v),
                egui::Button::new(tr("Join Regions")),
            )
            .clicked()
        {
            crate::region_edit::join_selected(p, v);
            ui.close();
        }
        let rep = crate::keys::hint(ui.ctx(), "region.repeat");
        if ui
            .add_enabled(
                sel.is_some(),
                egui::Button::new(tr("Repeat Regions")).shortcut_text(rep),
            )
            .clicked()
        {
            repeat_selected(p, v);
            ui.close();
        }
    });
    if undo_pick.is_some() {
        s.undo_cmd = undo_pick;
    }
    let (func, w) = menu_title(ui, &g, x, cy, tr("Functions"), id(("menu", "Functions")));
    x += w + 2.0;
    egui::Popup::menu(&func).show(|ui| {
        ui.set_min_width(260.0);
        if ui
            .add_enabled(
                sel.is_some(),
                egui::Button::new(tr("Set Locators by Regions")),
            )
            .clicked()
        {
            set_locators_by_region(p, v);
            ui.close();
        }
        ui.separator();
        if ui
            .add_enabled(
                crate::region_edit::can_quantize(p, v),
                egui::Button::new(tr("Quantize")),
            )
            .clicked()
        {
            crate::region_edit::quantize_selected(p, v);
            ui.close();
        }
        // Opens the window File > Bounce > Regions in Place… does.
        let bounce = !s.bouncing && !crate::bounce_regions::targets(p, v).is_empty();
        if ui
            .add_enabled(bounce, egui::Button::new(tr("Bounce in Place…")))
            .clicked()
        {
            s.file_menu.in_regions.asked = true;
            ui.close();
        }
        let convert = egui::Button::new(tr("Convert to New Sampler Track…"));
        if ui
            .add_enabled(crate::to_sampler::can_convert(p, v), convert)
            .clicked()
        {
            crate::to_sampler::convert(p, v);
            ui.close();
        }
        if ui
            .add_enabled(sel.is_some(), egui::Button::new(tr("Move to Playhead")))
            .clicked()
        {
            crate::region_edit::move_to_playhead(p, v);
            ui.close();
        }
    });
    let (view, w) = menu_title(ui, &g, x, cy, tr("View"), id(("menu", "View")));
    x += w + 10.0;
    egui::Popup::menu(&view).show(|ui| {
        ui.set_min_width(260.0);
        if ui.button(tr("Zoom to Fit")).clicked() {
            zoom_to_fit(p, v, lanes_w);
            ui.close();
        }
        if ui.button(tr("Zoom In")).clicked() {
            v.bar_w = (v.bar_w * 1.25).min(600.0);
            ui.close();
        }
        if ui.button(tr("Zoom Out")).clicked() {
            v.bar_w = (v.bar_w / 1.25).max(6.0);
            ui.close();
        }
        ui.separator();
        if ui.checkbox(&mut v.catch, tr("Catch Playhead")).clicked() {
            ui.close();
        }
        if ui
            .checkbox(&mut global_tracks, tr("Show Global Tracks"))
            .clicked()
        {
            toggle_global_tracks = true;
            ui.close();
        }
        if ui.button(tr("Configure Track Header…")).clicked() {
            s.track_dialog = Some(crate::track_dialogs::TrackDialog::Header);
            ui.close();
        }
    });

    // View buttons: grid (Live Loops) / list (Tracks, active).
    let r = Rect::from_center_size(pos2(x + 13.0, cy), vec2(26.0, 20.0));
    let _ = icon_button(ui, &g, r, "grid", false, draw_grid_icon);
    let r = Rect::from_center_size(pos2(x + 41.0, cy), vec2(26.0, 20.0));
    let _ = icon_button(ui, &g, r, "list", true, draw_list_icon);
    x += 66.0;
    if advanced {
        let r = Rect::from_center_size(pos2(x + 13.0, cy), vec2(26.0, 20.0));
        let _ = icon_button(ui, &g, r, "automation", false, draw_curve_icon);
        let r = Rect::from_center_size(pos2(x + 41.0, cy), vec2(26.0, 20.0));
        let _ = icon_button(ui, &g, r, "flex", false, draw_flex_icon);
        x += 56.0;
    }
    let r = Rect::from_center_size(pos2(x + 13.0, cy), vec2(26.0, 20.0));
    if icon_button(ui, &g, r, "catch", v.catch, draw_catch_icon).clicked() {
        v.catch = !v.catch;
    }
    let left_end = x + 34.0;

    // Right-hand side, laid out from the right edge.
    // Horizontal zoom (log scale, 6..600 points per bar).
    let hz = Rect::from_min_size(pos2(bar.right() - 72.0, cy - 6.0), vec2(64.0, 12.0));
    let (lo, hi) = (6f32.ln(), 600f32.ln());
    let t = ((v.bar_w.ln() - lo) / (hi - lo)).clamp(0.0, 1.0);
    let t2 = mini_slider(ui, &g, hz, "hzoom", t);
    if t2 != t {
        v.bar_w = (lo + t2 * (hi - lo)).exp();
    }
    draw_zoom_icon(&g, pos2(hz.left() - 13.0, cy), TEXT, false);
    // Vertical zoom (track height 36..140).
    let vz = Rect::from_min_size(pos2(hz.left() - 26.0 - 54.0, cy - 6.0), vec2(54.0, 12.0));
    let t = ((v.row_h - MIN_ROW_H) / (MAX_ROW_H - MIN_ROW_H)).clamp(0.0, 1.0);
    let t2 = mini_slider(ui, &g, vz, "vzoom", t);
    if t2 != t {
        v.row_h = MIN_ROW_H + t2 * (MAX_ROW_H - MIN_ROW_H);
    }
    draw_zoom_icon(&g, pos2(vz.left() - 13.0, cy), TEXT, true);
    // What fits between the two sides; the rest is left out rather than drawn on top.
    let mut rx = vz.left() - 30.0;
    // SNAP_W and DRAG_W allow for the English "Snap:" and "Drag:"; longer translations take
    // the difference from the room left.
    let label_w = |t: &str| {
        g.layout_no_wrap(t.to_owned(), FontId::proportional(12.5), TEXT_DIM)
            .size()
            .x
    };
    let longer = (label_w(tr("Snap:")) - label_w("Snap:")).max(0.0)
        + (label_w(tr("Drag:")) - label_w("Drag:")).max(0.0);
    let mut show = fit_toolbar(rx - left_end - longer);
    show.drag &= advanced;
    show.wave &= advanced;
    // Horizontal Auto Zoom, and Waveform Zoom to its left.
    if show.wave {
        let at = |x: f32| Rect::from_center_size(pos2(x, cy), vec2(22.0, 20.0));
        let fit = icon_button(
            ui,
            &g,
            at(rx - 11.0),
            "auto_zoom",
            v.tools.auto_zoom,
            |g, r, c| {
                let m = r.center();
                for x in [-6.0, 6.0] {
                    g.line_segment([m + vec2(x, -6.0), m + vec2(x, 6.0)], stroke(c));
                }
                g.line_segment([m + vec2(-3.5, 0.0), m + vec2(3.5, 0.0)], stroke(c));
            },
        );
        if fit.on_hover_text(tr("Horizontal Auto Zoom")).clicked() {
            v.tools.auto_zoom = !v.tools.auto_zoom;
        }
        let tall = icon_button(
            ui,
            &g,
            at(rx - 37.0),
            "wave_zoom",
            v.tools.wave_zoom,
            |g, r, c| {
                let m = r.center();
                for (i, h) in [2.0, 5.0, 7.0, 4.0, 6.0, 2.0].into_iter().enumerate() {
                    let x = i as f32 * 2.6 - 6.5;
                    g.line_segment([m + vec2(x, -h), m + vec2(x, h)], stroke(c));
                }
            },
        );
        if tall.on_hover_text(tr("Waveform Zoom")).clicked() {
            v.tools.wave_zoom = !v.tools.wave_zoom;
        }
    }
    if show.wave {
        rx -= 62.0;
    }

    if show.drag {
        rx = drag_menu(ui, &g, v, rx, cy);
    }
    if show.snap {
        rx = snap_menu(ui, &g, v, rx, cy);
    }
    if show.tools {
        tool_menus(ui, &g, v, rx, cy, advanced);
    }
    if toggle_global_tracks {
        crate::global_tracks::toggle(s);
    }
}

/// Which optional toolbar items are shown, given the free width between the left-hand group
/// and the zoom sliders. Logic hides toolbar items that do not fit; most useful first: Snap,
/// Drag, the two tool menus, then the waveform zoom buttons.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct ToolbarFit {
    snap: bool,
    drag: bool,
    tools: bool,
    wave: bool,
}

/// Widths (with their labels and gaps) of the optional toolbar items.
const SNAP_W: f32 = 204.0;
const DRAG_W: f32 = 160.0;
const TOOLS_W: f32 = 92.0;
const WAVE_W: f32 = 62.0;

fn fit_toolbar(free: f32) -> ToolbarFit {
    let mut left = free;
    let mut take = |w: f32| {
        let fits = left >= w;
        if fits {
            left -= w;
        }
        fits
    };
    let snap = take(SNAP_W);
    let drag = take(DRAG_W);
    let tools = take(TOOLS_W);
    let wave = take(WAVE_W);
    ToolbarFit {
        snap,
        drag,
        tools,
        wave,
    }
}

/// "Drag:" mode menu ending at `rx`; returns where the next item to its left ends.
fn drag_menu(ui: &Ui, g: &Painter, v: &mut TracksView, rx: f32, cy: f32) -> f32 {
    let drag_r = Rect::from_min_size(pos2(rx - 110.0, cy - 10.0), vec2(110.0, 20.0));
    let resp = popup_button(ui, g, drag_r, id(("popup", "drag")), v.drag_mode.label());
    egui::Popup::menu(&resp).show(|ui| {
        for m in DragMode::ALL {
            if ui.selectable_label(v.drag_mode == m, m.label()).clicked() {
                v.drag_mode = m;
                ui.close();
            }
        }
    });
    let label = g.text(
        pos2(drag_r.left() - 6.0, cy),
        Align2::RIGHT_CENTER,
        tr("Drag:"),
        FontId::proportional(12.5),
        TEXT_DIM,
    );
    label.left() - 8.0
}

/// "Snap:" menu ending at `rx`; returns where the next item to its left ends.
fn snap_menu(ui: &Ui, g: &Painter, v: &mut TracksView, rx: f32, cy: f32) -> f32 {
    let snap_r = Rect::from_min_size(pos2(rx - 150.0, cy - 10.0), vec2(150.0, 20.0));
    let resp = popup_button(ui, g, snap_r, id(("popup", "snap")), v.snap.label());
    egui::Popup::menu(&resp).show(|ui| {
        for m in Snap::ALL {
            if ui.selectable_label(v.snap == m, m.label()).clicked() {
                v.snap = m;
                ui.close();
            }
        }
        ui.separator();
        ui.checkbox(&mut v.mooring.on, tr("Snap to Grid"));
        ui.menu_button(tr("Division"), |ui| {
            for n in crate::mooring::DIVISIONS {
                let label = crate::mooring::division_label(n);
                if ui
                    .selectable_label(v.mooring.division == n, label)
                    .clicked()
                {
                    v.mooring.division = n;
                    ui.close();
                }
            }
        });
        ui.separator();
        if ui
            .selectable_label(v.mooring.relative, tr("Snap Regions to Relative Value"))
            .clicked()
        {
            v.mooring.relative = true;
            ui.close();
        }
        if ui
            .selectable_label(!v.mooring.relative, tr("Snap Regions to Absolute Value"))
            .clicked()
        {
            v.mooring.relative = false;
            ui.close();
        }
    });
    let label = g.text(
        pos2(snap_r.left() - 6.0, cy),
        Align2::RIGHT_CENTER,
        tr("Snap:"),
        FontId::proportional(12.5),
        TEXT_DIM,
    );
    label.left() - 12.0
}

/// The tool buttons ending at `rx`: the left-click tool (its icon shows the current tool) and,
/// with the advanced tools, the Command-click tool.
fn tool_menus(ui: &Ui, g: &Painter, v: &mut TracksView, rx: f32, cy: f32, advanced: bool) {
    let buttons: &[&str] = if advanced {
        &["tool_l", "tool_r"]
    } else {
        &["tool_l"]
    };
    for (i, key) in buttons.iter().enumerate() {
        let r = Rect::from_min_size(
            pos2(rx - 40.0 - (buttons.len() - 1 - i) as f32 * 44.0, cy - 10.0),
            vec2(40.0, 20.0),
        );
        let resp = ui.interact(r, id(*key), Sense::click());
        if resp.hovered() {
            g.rect_filled(r, 4.0, Color32::from_white_alpha(14));
        }
        let icon_at = pos2(r.left() + 13.0, cy);
        if i == 0 {
            draw_tool_icon(
                g,
                Rect::from_center_size(icon_at, vec2(14.0, 14.0)),
                v.tool,
                TEXT,
            );
        } else {
            draw_crosshair(g, icon_at, TEXT);
        }
        let c = pos2(r.right() - 9.0, cy + 1.0);
        g.add(Shape::line(
            vec![
                c + vec2(-3.0, -1.5),
                c + vec2(0.0, 1.5),
                c + vec2(3.0, -1.5),
            ],
            stroke(TEXT_DIM),
        ));
        if i == 0 {
            egui::Popup::menu(&resp)
                .frame(tool_menu_frame())
                .show(|ui| tool_menu_rows(ui, &mut v.tool));
        } else {
            // The Command-click tool: the Pointer means Command changes nothing.
            let mut tool = v.tools.command_tool.unwrap_or(TrackTool::Pointer);
            egui::Popup::menu(&resp)
                .frame(tool_menu_frame())
                .show(|ui| tool_menu_rows(ui, &mut tool));
            v.tools.command_tool = (tool != TrackTool::Pointer).then_some(tool);
        }
    }
}

/// The dark rounded panel behind the tool menu.
fn tool_menu_frame() -> Frame {
    Frame::new()
        .fill(TOOL_MENU_BG)
        .stroke(Stroke::new(1.0, Color32::from_rgb(0x18, 0x18, 0x18)))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::symmetric(0, 4))
}

/// The rows of Logic's tool menu, one per tool: a check mark for the current tool, the tool's
/// icon, then its name. The row under the pointer is blue; picking one closes the menu.
fn tool_menu_rows(ui: &mut Ui, tool: &mut TrackTool) {
    ui.set_width(TOOL_MENU_W);
    for t in TrackTool::MENU {
        let (rect, _) = ui.allocate_exact_size(vec2(TOOL_MENU_W, TOOL_ROW_H), Sense::hover());
        let resp = ui.interact(rect, id(("tool_row", t.name())), Sense::click());
        let lit = resp.hovered();
        let ink = if lit { Color32::WHITE } else { TOOL_ROW_TEXT };
        let mid = rect.center().y;
        let g = ui.painter();
        if lit {
            g.rect_filled(rect.shrink2(vec2(4.0, 0.0)), 4.0, TOOL_ROW_LIT);
        }
        if *tool == t {
            // The check mark is drawn with two strokes: the built-in font has no tick.
            let c = pos2(rect.left() + 14.0, mid);
            g.add(Shape::line(
                vec![
                    c + vec2(-4.0, 0.0),
                    c + vec2(-1.5, 2.5),
                    c + vec2(4.0, -3.0),
                ],
                stroke(ink),
            ));
        }
        let icon = Rect::from_center_size(pos2(rect.left() + 32.0, mid), vec2(14.0, 14.0));
        draw_tool_icon(g, icon, t, ink);
        g.text(
            pos2(rect.left() + 48.0, mid),
            Align2::LEFT_CENTER,
            tr(t.name()),
            FontId::proportional(13.0),
            ink,
        );
        if resp.clicked() {
            *tool = t;
            ui.close();
        }
    }
}

// ------------------------------------------------------------------ right-click menus

/// The lines of a right-click menu as the studio lays them out. What is picked is run once the
/// menus are drawn.
fn ctx_items(ui: &mut Ui, items: Vec<Item<CtxAction>>, picked: &mut Option<CtxAction>) {
    for item in items {
        match item {
            Item::Action {
                text,
                enabled,
                action,
                ..
            } => {
                let button = egui::Button::new(text);
                let button = match action {
                    // These show no room for a key.
                    CtxAction::CreateMidiRegion { .. }
                    | CtxAction::CreatePatternRegion { .. }
                    | CtxAction::CreateDrummerRegion { .. }
                    | CtxAction::ZoomToFit
                    | CtxAction::CreateStack(_)
                    | CtxAction::DeleteTrack(_) => button,
                    _ => {
                        let key = action.shortcut_id();
                        let key = key.map(|id| crate::keys::hint(ui.ctx(), id));
                        button.shortcut_text(key.unwrap_or_default())
                    }
                };
                if ui.add_enabled(enabled, button).clicked() {
                    *picked = Some(action);
                }
            }
            Item::Sub { text, items, .. } => {
                ui.menu_button(text, |ui| ctx_items(ui, items, picked));
            }
            Item::Separator => {
                ui.separator();
            }
            Item::Label(text) => {
                ui.label(text);
            }
        }
    }
}

// ------------------------------------------------------------------ drawing

// ------------------------------------------------------------------ take folders

/// The triangle that opens and closes a take folder, at the left of its header.
fn folder_toggle_rect(full: Rect) -> Rect {
    Rect::from_min_size(full.min, vec2(FOLDER_TOGGLE_W, FOLDER_HEAD_H))
}

/// The row of take number `take` (0 = first take) in an opened folder: the latest take is on
/// top, as in Logic. `full` is the folder's own rectangle.
fn take_row_rect(full: Rect, takes: usize, take: usize) -> Rect {
    Rect::from_min_size(
        pos2(full.left(), take_row_top(full.bottom(), takes, take)),
        vec2(full.width(), TAKE_ROW_H - 2.0),
    )
}

/// The waveform of audio take `take` between the folder's beats `range`, inside `body`.
/// `whole` is where the folder starts and how wide it is.
fn draw_take_wave(
    g: &Painter,
    body: Rect,
    whole: (f32, f32),
    folder: &crate::model::TakeFolder,
    take: usize,
    range: (f32, f32),
    ink: Color32,
) {
    let audio = folder.takes.get(take).and_then(|t| t.audio.as_ref());
    let Some(peaks) = audio.and_then(|a| a.peaks.get()) else {
        return;
    };
    let px = whole.1 / folder.len.max(1e-3);
    let part = Rect::from_min_max(
        pos2((whole.0 + range.0 * px).max(body.left()), body.top()),
        pos2((whole.0 + range.1 * px).min(body.right()), body.bottom()),
    );
    if part.width() > 0.0 {
        draw_peaks(g, part, whole, peaks, 1.0, false, ink);
    }
}

/// A take folder as Logic draws it: a yellow header with the name and a triangle, and under
/// it the comp, the stretches of the takes that play, side by side with thin lines between.
/// Opened, a row for each take follows, the stretches the comp uses lit in the region colour.
#[allow(clippy::too_many_arguments)]
fn draw_take_folder(
    g: &Painter,
    full: Rect,
    track: &Track,
    region: &Region,
    folder: &crate::model::TakeFolder,
    beat_px: f32,
    selected: bool,
    silenced: bool,
) {
    let base = base_color(track, region.params.mute, region.params.color);
    let state = RegionState {
        // A silenced folder is not lit by being selected.
        selected: selected && !silenced,
        recording: false,
        silenced,
    };
    let colors = region_colors(base, state);
    let (fill, ink) = (colors.body.color32(), colors.ink.color32());
    let head_h = FOLDER_HEAD_H.min(full.height() * 0.4);
    let round = 4;
    let body = Rect::from_min_max(pos2(full.left(), full.top() + head_h), full.max);
    // The comp: one block per stretch, rounded at the ends of the folder only.
    let last = folder.comp.len().saturating_sub(1);
    for (i, seg) in folder.comp.iter().enumerate() {
        let x0 = (full.left() + seg.start * beat_px).max(full.left());
        let x1 = (full.left() + seg.end * beat_px).min(full.right());
        if x1 <= x0 {
            continue;
        }
        g.rect_filled(
            Rect::from_min_max(pos2(x0, body.top()), pos2(x1, body.bottom())),
            egui::CornerRadius {
                nw: 0,
                ne: 0,
                sw: if i == 0 { round } else { 0 },
                se: if i == last { round } else { 0 },
            },
            fill,
        );
    }
    // The header.
    let head = Rect::from_min_size(full.min, vec2(full.width(), head_h));
    let head_fill = if silenced {
        Color32::from_gray(0x70)
    } else {
        FOLDER_YELLOW.color32()
    };
    g.rect_filled(
        head,
        egui::CornerRadius {
            nw: round,
            ne: round,
            sw: 0,
            se: 0,
        },
        head_fill,
    );
    let dark = Color32::from_rgb(40, 30, 0);
    // The triangle: pointing right when closed, down when opened.
    let c = pos2(full.left() + 8.0, head.center().y);
    let tri = if folder.open {
        vec![
            c + vec2(-3.5, -2.0),
            c + vec2(3.5, -2.0),
            c + vec2(0.0, 3.0),
        ]
    } else {
        vec![
            c + vec2(-2.0, -3.5),
            c + vec2(-2.0, 3.5),
            c + vec2(3.0, 0.0),
        ]
    };
    g.add(Shape::convex_polygon(tri, dark, Stroke::NONE));
    g.text(
        head.left_center() + vec2(16.0, 0.0),
        Align2::LEFT_CENTER,
        &region.name,
        FontId::proportional(10.5),
        dark,
    );
    // Where one stretch gives way to the next: a notch in the header and a line below it.
    for seg in folder.comp.iter().skip(1) {
        let x = full.left() + seg.start * beat_px;
        if x <= full.left() || x >= full.right() {
            continue;
        }
        g.line_segment(
            [pos2(x, head.bottom() - 4.0), pos2(x, head.bottom())],
            Stroke::new(1.0, dark),
        );
        g.line_segment(
            [pos2(x, body.top()), pos2(x, body.bottom())],
            Stroke::new(1.0, Color32::from_black_alpha(150)),
        );
    }
    // What the comp plays.
    let (lo, hi) = pitch_range(&region.notes);
    let inner = Rect::from_min_max(
        pos2(body.left(), body.top() + 2.0),
        body.max - vec2(0.0, 2.0),
    );
    draw_note_lines(
        g,
        inner,
        full.left(),
        beat_px,
        region.notes.iter(),
        lo,
        hi,
        ink,
    );
    // Audio takes: each stretch of the comp shows its take's sound.
    let whole = (full.left(), folder.len * beat_px);
    for seg in &folder.comp {
        draw_take_wave(g, inner, whole, folder, seg.take, (seg.start, seg.end), ink);
    }
    let border = if selected {
        SELECTED_EDGE
    } else {
        Color32::from_black_alpha(110)
    };
    g.rect_stroke(
        full,
        egui::CornerRadius::same(round),
        Stroke::new(1.0, border),
        StrokeKind::Inside,
    );

    // The takes, newest on top.
    if folder.open {
        for (take_idx, take) in folder.takes.iter().enumerate() {
            let row = take_row_rect(full, folder.takes.len(), take_idx);
            g.rect_filled(row, 3.0, Color32::from_gray(0x3a));
            let row_inner =
                Rect::from_min_max(pos2(row.left(), row.top() + 2.0), row.max - vec2(0.0, 2.0));
            let (lo, hi) = pitch_range(&take.notes);
            // The stretches of this take that the comp plays are lit.
            for seg in folder.comp.iter().filter(|s| s.take == take_idx) {
                let x0 = (full.left() + seg.start * beat_px).max(full.left());
                let x1 = (full.left() + seg.end * beat_px).min(full.right());
                if x1 > x0 {
                    g.rect_filled(
                        Rect::from_min_max(pos2(x0, row.top()), pos2(x1, row.bottom())),
                        3.0,
                        fill,
                    );
                }
            }
            let used = |start: f32| {
                folder
                    .comp
                    .iter()
                    .any(|s| s.take == take_idx && start >= s.start && start < s.end)
            };
            draw_note_lines(
                g,
                row_inner,
                full.left(),
                beat_px,
                take.notes.iter().filter(|n| used(n.start)),
                lo,
                hi,
                ink,
            );
            draw_note_lines(
                g,
                row_inner,
                full.left(),
                beat_px,
                take.notes.iter().filter(|n| !used(n.start)),
                lo,
                hi,
                Color32::from_gray(0x86),
            );
            let grey = Color32::from_gray(0x86);
            let all = (0.0, folder.len);
            draw_take_wave(g, row_inner, whole, folder, take_idx, all, grey);
            for seg in folder.comp.iter().filter(|s| s.take == take_idx) {
                let range = (seg.start, seg.end);
                draw_take_wave(g, row_inner, whole, folder, take_idx, range, ink);
            }
            g.text(
                row.left_top() + vec2(5.0, 1.0),
                Align2::LEFT_TOP,
                trf("Take {}", &[&(take_idx + 1)]),
                FontId::proportional(9.5),
                Color32::from_white_alpha(200),
            );
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_region(
    g: &Painter,
    rr: Rect,
    full: Rect,
    track: &Track,
    region: &Region,
    fades: (f32, f32),
    beat_px: f32,
    selected: bool,
    recording: bool,
    silenced: bool,
    wave: f32,
    seed: u32,
) {
    // Muted regions are drawn grey, like Logic.
    let base = base_color(track, region.params.mute, region.params.color);
    let state = RegionState {
        selected,
        recording,
        silenced,
    };
    let colors = region_colors(base, state);
    let body = colors.body.color32();
    g.rect_filled(rr, 3.0, body);
    let head_h = 14.0f32.min(rr.height() * 0.4);
    let head = Rect::from_min_size(rr.min, vec2(rr.width(), head_h));
    g.rect_filled(
        head,
        egui::CornerRadius {
            nw: 3,
            ne: 3,
            sw: 0,
            se: 0,
        },
        colors.head.color32(),
    );
    let name_color = colors.name.color32();
    if let Some(generated) = &region.generated {
        if head.width() > 44.0 {
            draw_generated_mark(
                g,
                head,
                matches!(generated.source, crate::model::Generator::Drummer(_)),
                name_color,
            );
        }
    }
    g.text(
        head.left_center() + vec2(5.0, 0.0),
        Align2::LEFT_CENTER,
        &region.name,
        FontId::proportional(10.5),
        name_color,
    );
    let inner = Rect::from_min_max(
        pos2(rr.left(), head.bottom() + 2.0),
        rr.max - vec2(0.0, 2.0),
    );
    // A Flex edit: its mode in the corner of the name bar and its markers over the waveform.
    if let Some(f) = region.audio.as_ref().and_then(|a| a.flex.as_ref()) {
        if head.width() > 90.0 {
            let mark = if f.pitch.is_empty() {
                crate::flex_edit::mode_label(f.mode).to_string()
            } else {
                format!("{} ♪", crate::flex_edit::mode_label(f.mode))
            };
            g.text(
                head.right_center() - vec2(5.0, 0.0),
                Align2::RIGHT_CENTER,
                mark,
                FontId::proportional(9.5),
                name_color,
            );
        }
        // Markers are placed on the result's length, as the pointer is mapped to it.
        let (from, secs) = region
            .audio
            .as_ref()
            .map_or((0.0, 1.0), crate::flex_edit::shown_span);
        for m in &f.markers {
            let x = full.left() + ((m.dst - from) / secs) as f32 * full.width();
            if x > inner.left() && x < inner.right() {
                g.line_segment(
                    [pos2(x, inner.top()), pos2(x, inner.bottom())],
                    Stroke::new(1.0, Color32::from_rgb(0xff, 0xb0, 0x30).gamma_multiply(0.7)),
                );
            }
        }
    }
    let ink = colors.ink.color32();
    let edit = region.audio.is_some() || track.kind == TrackKind::Audio;
    // A sung region (Aria) shows its notes, not the waveform of the voice made from them.
    let sung = track.kind == TrackKind::Aria;
    if let Some((a, peaks)) = region
        .audio
        .as_ref()
        .filter(|_| !sung)
        .and_then(|a| Some((a, a.peaks.get()?)))
    {
        let gain = 10f32.powf(region.params.gain_db / 20.0) * wave;
        let full_x = (full.left(), full.width());
        // A piece of a split draws only the part of the file it plays.
        draw_peaks(
            g,
            inner,
            full_x,
            a.peaks_part(peaks),
            gain,
            region.params.reverse,
            ink,
        );
    } else if region.audio.is_some() && !sung {
        g.line_segment(
            [
                pos2(inner.left(), inner.center().y),
                pos2(inner.right(), inner.center().y),
            ],
            Stroke::new(1.0, ink),
        );
    } else if track.kind == TrackKind::Audio {
        fake_waveform(g, inner, full.left(), beat_px, ink, seed);
    } else if !region.notes.is_empty() {
        let (step, mid) = note_step(inner.height(), pitch_range(&region.notes));
        for n in &region.notes {
            let nx = full.left() + n.start * beat_px;
            if nx > inner.right() || nx + n.len * beat_px < inner.left() {
                continue;
            }
            let ny = inner.center().y - (n.pitch as f32 - mid) * step;
            let nr = Rect::from_min_max(
                pos2(nx.max(inner.left()), ny - 0.75),
                pos2(
                    (nx + (n.len * beat_px).max(2.0)).min(inner.right()),
                    ny + 0.75,
                ),
            );
            g.rect_filled(nr, 0.0, ink);
        }
    }
    if edit {
        draw_fades(g, rr, inner, full, region, fades, beat_px);
    }
    let border = if recording {
        Color32::from_rgb(120, 22, 22)
    } else if selected {
        SELECTED_EDGE
    } else if silenced {
        Color32::from_gray(0x44)
    } else {
        Color32::from_black_alpha(110)
    };
    if selected && !recording {
        // Logic outlines a selected region in yellow-green with a dark line around it.
        g.rect_stroke(
            rr,
            3.0,
            Stroke::new(1.0, Color32::from_black_alpha(220)),
            StrokeKind::Outside,
        );
    }
    g.rect_stroke(rr, 3.0, Stroke::new(1.0, border), StrokeKind::Inside);
}

/// A small mark at the right of a region's header that tells a Drummer region (a drum with
/// its sticks) from a Pattern region (a grid of steps).
fn draw_generated_mark(g: &Painter, head: Rect, drummer: bool, color: Color32) {
    let c = pos2(head.right() - 10.0, head.center().y);
    let stroke = Stroke::new(1.0, color);
    if drummer {
        g.rect_stroke(
            Rect::from_center_size(c + vec2(0.0, 1.5), vec2(8.0, 4.5)),
            1.0,
            stroke,
            StrokeKind::Middle,
        );
        g.line_segment([c + vec2(-4.0, -2.0), c + vec2(-1.0, -4.5)], stroke);
        g.line_segment([c + vec2(4.0, -2.0), c + vec2(1.0, -4.5)], stroke);
    } else {
        for row in 0..2 {
            for col in 0..3 {
                let at = c + vec2(col as f32 * 3.6 - 3.6, row as f32 * 3.6 - 1.8);
                g.rect_filled(Rect::from_center_size(at, vec2(2.6, 2.6)), 0.5, color);
            }
        }
    }
}

/// Demo audio tracks without a file get a stable pseudo-waveform. `rect` is the visible part
/// of the region; `x0` is where the whole region starts on screen.
fn fake_waveform(g: &Painter, rect: Rect, x0: f32, beat_px: f32, col: Color32, seed: u32) {
    let mid = rect.center().y;
    // Start on the same 2-px grid as the region's left edge, so columns do not shimmer.
    let mut x = x0 + ((rect.left() - x0) / 2.0).floor().max(0.0) * 2.0;
    while x < rect.right() {
        let h = fake_level(seed, (x - x0) / beat_px.max(1e-3)) * rect.height() * 0.45;
        g.line_segment([pos2(x, mid - h), pos2(x, mid + h)], Stroke::new(1.0, col));
        x += 2.0;
    }
}

/// Shades what the region's fades take away: a triangle from the region's start up to where
/// the fade in ends, and one down to the region's end for the fade out, with the curve's line.
fn draw_fades(
    g: &Painter,
    rr: Rect,
    inner: Rect,
    full: Rect,
    region: &Region,
    (fin, fout): (f32, f32),
    beat_px: f32,
) {
    if fin <= 0.0 && fout <= 0.0 {
        return;
    }
    let g = g.with_clip_rect(g.clip_rect().intersect(rr));
    let shade = Color32::from_black_alpha(110);
    let line = Stroke::new(1.2, Color32::from_white_alpha(220));
    let curve = |x: f32| match region.params.fade_curve {
        prowave_engine::FadeCurve::Linear => x,
        prowave_engine::FadeCurve::EqualPower => (x * std::f32::consts::FRAC_PI_2).sin(),
        prowave_engine::FadeCurve::SCurve => x * x * (3.0 - 2.0 * x),
    };
    // `x0` where the fade is silent, `x1` where it reaches full level.
    let fade = |x0: f32, x1: f32| {
        const STEPS: usize = 16;
        let pts: Vec<Pos2> = (0..=STEPS)
            .map(|k| {
                let t = k as f32 / STEPS as f32;
                let y = inner.bottom() - curve(t) * inner.height();
                pos2(x0 + (x1 - x0) * t, y)
            })
            .collect();
        for w in pts.windows(2) {
            let (a, b) = (w[0], w[1]);
            g.add(Shape::convex_polygon(
                vec![pos2(a.x, inner.top()), pos2(b.x, inner.top()), b, a],
                shade,
                Stroke::NONE,
            ));
        }
        g.add(Shape::line(pts, line));
    };
    if fin > 0.0 {
        fade(full.left(), full.left() + fin * beat_px);
    }
    if fout > 0.0 {
        fade(full.right(), full.right() - fout * beat_px);
    }
}

/// Draws a recorded waveform: `full_x` is the left edge and width of the whole region on
/// screen, `gain` its region gain (linear) and `reverse` plays it back to front.
fn draw_peaks(
    g: &Painter,
    body: Rect,
    (x0, full_w): (f32, f32),
    peaks: &[(f32, f32)],
    gain: f32,
    reverse: bool,
    col: Color32,
) {
    if peaks.is_empty() || full_w <= 0.0 {
        return;
    }
    let mid = body.center().y;
    let half = body.height() * 0.48;
    let mut x = body.left().floor();
    while x < body.right() {
        let part = ((x - x0) / full_w, (x + 1.0 - x0) / full_w);
        let Some((lo, hi)) = waveform_column(peaks, part, gain, reverse) else {
            break;
        };
        g.line_segment(
            [pos2(x, mid - hi * half), pos2(x, mid - lo * half)],
            Stroke::new(1.0, col),
        );
        x += 1.0;
    }
}

/// Triangle pointing down (open) or right (folded), drawn as a shape so it needs no font glyph.
fn disclosure_triangle(g: &Painter, c: Pos2, open: bool, col: Color32) {
    let pts = if open {
        vec![
            c + vec2(-4.0, -2.5),
            c + vec2(4.0, -2.5),
            c + vec2(0.0, 3.5),
        ]
    } else {
        vec![
            c + vec2(-2.5, -4.0),
            c + vec2(-2.5, 4.0),
            c + vec2(3.5, 0.0),
        ]
    };
    g.add(Shape::convex_polygon(pts, col, Stroke::NONE));
}

/// A folder's M and S buttons: they set the same state on every track inside the folder.
fn folder_buttons(ui: &Ui, g: &Painter, p: &mut Project, i: usize, x: f32, y: f32, selected: bool) {
    let size = vec2(18.0, 15.0);
    let (mute, solo) = (p.tracks[i].mute, p.tracks[i].solo);
    if header_button(
        ui,
        g,
        Rect::from_min_size(pos2(x, y), size),
        (i, "m"),
        "M",
        mute,
        MUTE_ON,
        selected,
    ) {
        p.set_folder_flags(i, Some(!mute), None);
    }
    if header_button(
        ui,
        g,
        Rect::from_min_size(pos2(x + 21.0, y), size),
        (i, "s"),
        "S",
        solo,
        SOLO_ON,
        selected,
    ) {
        p.set_folder_flags(i, None, Some(!solo));
    }
}

const SLIDER_W: f32 = 58.0;
const SLIDER_H: f32 = 14.0;

/// Draws track `i`'s header and returns the response of its background (for the right-click
/// menu; the buttons on it handle their own clicks).
/// The volume slider of a track header (dB, -60..+6; double-click resets to 0 dB) with the level
/// meters inside it.
fn volume_slider(
    ui: &Ui,
    g: &Painter,
    t: &mut Track,
    i: usize,
    hdr: Rect,
    peaks: (f32, f32),
    silenced: bool,
) {
    // Volume slider (dB, -60..+6; double-click resets to 0 dB) and pan knob.
    // Logic's slider: a dark pill with a grey thumb that stays inside it.
    let sl = Rect::from_min_size(
        pos2(hdr.right() - 98.0, hdr.center().y - SLIDER_H / 2.0),
        vec2(SLIDER_W, SLIDER_H),
    );
    let travel = (sl.left() + SLIDER_H / 2.0, sl.right() - SLIDER_H / 2.0);
    let resp = ui.interact(
        sl.expand2(vec2(4.0, 6.0)),
        id(("vol", i)),
        Sense::click_and_drag(),
    );
    if let Some(pt) = resp.interact_pointer_pos() {
        let f = (pt.x - travel.0) / (travel.1 - travel.0);
        t.volume_db = slider_to_db(f.clamp(0.0, 1.0));
    }
    if resp.double_clicked() {
        t.volume_db = 0.0;
    }
    drag_feedback(ui.ctx(), &resp, || volume_text(t.volume_db));
    g.rect_filled(sl, SLIDER_H / 2.0, Color32::from_rgb(55, 54, 54));
    // Level meter inside the pill, as in Logic: two thin bars (L over R) that follow the
    // slider's own scale, green, yellow from -6 dB and red above 0 dB.
    let silent = t.mute || silenced;
    for (k, peak) in [peaks.0, peaks.1].into_iter().enumerate() {
        let db = crate::mixer::lin_to_db(peak);
        if db <= -60.0 {
            continue;
        }
        let y = sl.center().y - 3.0 + k as f32 * 3.5;
        let x0 = sl.left() + 3.0;
        let x_at = |db: f32| x0 + (sl.right() - 3.0 - x0) * db_to_slider(db);
        let mut from = -60.0f32;
        for edge in [-6.0f32, 0.0, 6.0] {
            let to = db.min(edge);
            if to > from {
                let r = Rect::from_min_max(pos2(x_at(from), y), pos2(x_at(to), y + 2.5));
                let color = if silent {
                    Color32::from_gray(0x70)
                } else {
                    crate::mixer::meter_colour(to - 0.01)
                };
                g.rect_filled(r, 1.0, color);
            }
            from = edge;
        }
    }
    let knob = pos2(
        travel.0 + (travel.1 - travel.0) * db_to_slider(t.volume_db),
        sl.center().y,
    );
    g.circle_filled(knob, SLIDER_H / 2.0 - 1.0, Color32::from_rgb(136, 134, 135));
    g.circle_stroke(
        knob,
        SLIDER_H / 2.0 - 1.0,
        Stroke::new(1.0, Color32::from_rgb(98, 97, 97)),
    );
}

/// The pan knob of a track header (drag up or down; double-click centres it).
fn pan_knob(ui: &Ui, g: &Painter, t: &mut Track, i: usize, hdr: Rect) {
    let kc = pos2(hdr.right() - 22.0, hdr.center().y);
    let kresp = ui.interact(
        Rect::from_center_size(kc, vec2(22.0, 22.0)),
        id(("pan", i)),
        Sense::click_and_drag(),
    );
    if kresp.dragged() {
        t.pan = (t.pan - kresp.drag_delta().y * 0.01).clamp(-1.0, 1.0);
    }
    drag_feedback(ui.ctx(), &kresp, || pan_text(t.pan));
    if kresp.double_clicked() {
        t.pan = 0.0;
    }
    crate::widgets::draw_knob(g, kc, 9.0, t.pan);
}

/// What a track header shows besides the project: the level meters, whether solo silences the
/// track, and whether the track is among the selected ones (Shift- or Command-click).
#[derive(Clone, Copy)]
struct HeaderState {
    peaks: (f32, f32),
    silenced: bool,
    picked: bool,
}

fn header(
    ui: &Ui,
    g: &Painter,
    p: &mut Project,
    i: usize,
    hdr: Rect,
    state: HeaderState,
) -> egui::Response {
    let HeaderState {
        peaks,
        silenced,
        picked,
    } = state;
    let selected = p.selected_track == i || picked;
    // Track > Configure Track Header: the parts the user hid are not drawn (their space stays).
    let (show_number, show_icon, show_name, show_buttons, show_volume, show_pan) = (
        !p.header_hidden.contains(&HeaderPart::Number),
        !p.header_hidden.contains(&HeaderPart::Icon),
        !p.header_hidden.contains(&HeaderPart::Name),
        !p.header_hidden.contains(&HeaderPart::Buttons),
        !p.header_hidden.contains(&HeaderPart::Volume),
        !p.header_hidden.contains(&HeaderPart::Pan),
    );
    g.rect_filled(hdr, 0.0, if selected { HEADER_SEL } else { HEADER_BG });
    g.line_segment(
        [hdr.left_bottom(), hdr.right_bottom()],
        Stroke::new(1.0, Color32::from_gray(0x2a)),
    );
    let num = Rect::from_min_size(hdr.min, vec2(NUM_W, hdr.height()));
    if show_number {
        g.text(
            num.center(),
            Align2::CENTER_CENTER,
            (i + 1).to_string(),
            FontId::proportional(12.0),
            TEXT_DIM,
        );
    }
    // The click that selects the track is handled by the caller, which knows the modifier keys.
    let resp = ui.interact(hdr, id(("hdr", i)), Sense::click());

    let h = hdr.height();
    let icon_size = (h - 14.0).clamp(22.0, 40.0);
    let indent = f32::from(p.tracks[i].indent) * INDENT_W;
    // A track stack's parent: the arrow folds its tracks, and its level and mute reach them.
    let folder = p.tracks[i].is_stack_parent();
    let content_x = hdr.left() + NUM_W + 6.0 + indent;
    if folder {
        // Fold arrow: click to hide or show the tracks inside.
        let arrow = Rect::from_center_size(pos2(content_x + 5.0, hdr.center().y), vec2(14.0, 20.0));
        if ui
            .interact(arrow, id(("fold", i)), Sense::click())
            .clicked()
        {
            p.tracks[i].folded = !p.tracks[i].folded;
        }
        disclosure_triangle(g, arrow.center(), !p.tracks[i].folded, TEXT_DIM);
    }
    if p.tracks[i].indent > 0 {
        // The tracks inside a stack are marked with a thin bar at the left of their block.
        let x = hdr.left() + NUM_W + 6.0 + f32::from(p.tracks[i].indent - 1) * INDENT_W + 5.0;
        g.line_segment(
            [pos2(x, hdr.top()), pos2(x, hdr.bottom())],
            Stroke::new(1.0, STACK_COLOR.color32()),
        );
    }
    let icon = Rect::from_min_size(
        pos2(
            content_x + if folder { 14.0 } else { 0.0 },
            hdr.center().y - icon_size / 2.0,
        ),
        vec2(icon_size, icon_size),
    );
    if show_icon {
        draw_icon(g, icon, track_icon(&p.tracks[i]));
    }

    let name_x = icon.right() + 10.0;
    let compact = h < 46.0;
    let name_y = if compact {
        hdr.center().y
    } else {
        hdr.center().y - 9.0
    };
    let name_w = hdr.right() - 122.0 - name_x;
    let name_galley = g.layout_no_wrap(p.tracks[i].name.clone(), FontId::proportional(13.0), TEXT);
    let clip = g.with_clip_rect(
        Rect::from_min_size(pos2(name_x, hdr.top()), vec2(name_w.max(20.0), h))
            .intersect(g.clip_rect()),
    );
    if show_name {
        clip.galley(
            pos2(name_x, name_y - name_galley.size().y / 2.0),
            name_galley,
            TEXT,
        );
    }

    // A folder only has M and S, which act on everything inside it, and no volume or pan.
    if folder {
        if !compact && show_buttons {
            folder_buttons(ui, g, p, i, name_x, hdr.center().y + 3.0, selected);
        }
        // A stack's level scales the tracks inside it; a Summing Stack is a strip, so it has a
        // pan knob too. A folder track has no pan.
        if show_volume {
            volume_slider(ui, g, &mut p.tracks[i], i, hdr, peaks, silenced);
        }
        if show_pan && p.tracks[i].kind == TrackKind::Aux {
            pan_knob(ui, g, &mut p.tracks[i], i, hdr);
        }
        return resp;
    }

    // M S R (I) buttons under the name (compact tracks: hidden, like Logic at small heights).
    let audio = p.tracks[i].kind == TrackKind::Audio;
    let t = &mut p.tracks[i];
    if !compact && show_buttons {
        let by = hdr.center().y + 3.0;
        let mut bx = name_x;
        let size = vec2(18.0, 15.0);
        if header_button(
            ui,
            g,
            Rect::from_min_size(pos2(bx, by), size),
            (i, "m"),
            "M",
            t.mute,
            MUTE_ON,
            selected,
        ) {
            t.mute = !t.mute;
        }
        bx += 21.0;
        if header_button(
            ui,
            g,
            Rect::from_min_size(pos2(bx, by), size),
            (i, "s"),
            "S",
            t.solo,
            SOLO_ON,
            selected,
        ) {
            t.solo = !t.solo;
        }
        bx += 21.0;
        // Aux and Folder tracks hold no regions, so there is nothing to record into.
        if t.kind.has_regions()
            && header_button(
                ui,
                g,
                Rect::from_min_size(pos2(bx, by), size),
                (i, "r"),
                "R",
                t.rec,
                REC_ON,
                selected,
            )
        {
            t.rec = !t.rec;
        }
        if audio {
            bx += 21.0;
            if header_button(
                ui,
                g,
                Rect::from_min_size(pos2(bx, by), size),
                (i, "i"),
                "I",
                t.monitor,
                MON_ON,
                selected,
            ) {
                t.monitor = !t.monitor;
            }
        }
    }

    if show_volume {
        volume_slider(ui, g, t, i, hdr, peaks, silenced);
    }
    if show_pan {
        pan_knob(ui, g, t, i, hdr);
    }
    resp
}

// ------------------------------------------------------------------ main view

/// Height of the Master strip (Track > Show Master Track).
const MASTER_STRIP_H: f32 = 36.0;

/// The Master strip: its name and the master fader, the same control as the transport's.
fn master_strip(ui: &mut Ui, p: &mut Project, rect: Rect, meters: &crate::mixer::Meters) {
    let g = ui.painter_at(rect);
    g.rect_filled(rect, 0.0, HEADER_BG);
    g.line_segment(
        [rect.left_top(), rect.right_top()],
        Stroke::new(1.0, Color32::from_gray(0x2a)),
    );
    g.text(
        pos2(rect.left() + 12.0, rect.center().y),
        Align2::LEFT_CENTER,
        tr("Master"),
        FontId::proportional(13.0),
        TEXT,
    );
    let slider = Rect::from_min_max(
        pos2(rect.left() + 96.0, rect.center().y - 11.0),
        pos2(rect.right() - 16.0, rect.center().y + 11.0),
    );
    crate::transport::master_volume(
        ui,
        &g,
        p,
        slider,
        Some(meters.master),
        id(("tracks", "master")),
    );
}

pub fn show(ui: &mut Ui, p: &mut Project, s: &mut UiState, meters: &crate::mixer::Meters) {
    // Regions removed or moved by an undo or a track change are no longer selected.
    s.tracks.prune(p);
    let rec_targets: Vec<(usize, usize)> = s
        .rec
        .target()
        .into_iter()
        .chain(s.audio_rec.regions())
        .collect();
    let full = ui.available_rect_before_wrap();
    ui.allocate_rect(full, Sense::hover());
    // Track > Show Master Track: a strip along the bottom, outside the scrolling tracks.
    let master_h = if p.show_master_track {
        MASTER_STRIP_H
    } else {
        0.0
    };
    let area = Rect::from_min_max(full.min, pos2(full.right(), full.bottom() - master_h));
    if p.show_master_track {
        let strip = Rect::from_min_max(pos2(full.left(), area.bottom()), full.max);
        master_strip(ui, p, strip, meters);
    }
    let tb = Rect::from_min_size(area.min, vec2(area.width(), TOOLBAR_H));
    let ruler_y = tb.bottom();
    // View > Show Ruler and Show Track Header take their room away when off.
    let ruler_h = if s.view.ruler { RULER_H } else { 0.0 };
    let header_w = if s.view.track_header { HEADER_W } else { 0.0 };
    // Global tracks between the ruler and the tracks.
    let tracks_y = ruler_y + ruler_h + crate::global_tracks::height(s);
    let headers = Rect::from_min_max(
        pos2(area.left(), tracks_y),
        pos2(area.left() + header_w, area.bottom()),
    );
    let lanes = Rect::from_min_max(pos2(area.left() + header_w, tracks_y), area.max);
    let ruler = Rect::from_min_max(
        pos2(lanes.left(), ruler_y),
        pos2(area.right(), ruler_y + ruler_h),
    );
    let corner = Rect::from_min_max(
        pos2(area.left(), ruler_y),
        pos2(headers.right(), ruler.bottom()),
    );

    toolbar(ui, p, s, tb, lanes.width());

    // Zoom is counted in pixels per bar of the first bar's length.
    let bpb = p.bar_len(0);
    let v = &mut s.tracks;
    v.lanes_w = lanes.width();

    // ---- wheel: scroll; Shift = horizontal; Ctrl/Cmd = horizontal zoom around the pointer
    let hover = ui.input(|i| i.pointer.hover_pos());
    if hover.is_some_and(|pt| lanes.contains(pt) || headers.contains(pt) || ruler.contains(pt)) {
        let (delta, mods) = ui.input(|i| (i.smooth_scroll_delta, i.modifiers));
        let pointer_x = hover.map_or(lanes.left(), |p| p.x) - lanes.left();
        let held = (mods.command, mods.shift);
        wheel(v, bpb, pointer_x, (delta.x, delta.y), held);
    }
    let rows = row_layout(p, v.row_h);
    clamp_scroll(v, &rows, lanes.height());

    if v.tools.auto_zoom {
        zoom_to_fit(p, v, lanes.width());
    }
    let beat_px = v.bar_w / bpb as f32;
    catch_playhead(v, p, beat_px, lanes.width());
    let (scroll_x, scroll_y) = (v.scroll_x, v.scroll_y);
    let x_of = |beat: f64| lanes.left() + beat as f32 * beat_px - scroll_x;
    let beat_of = |x: f32| ((x - lanes.left() + scroll_x) / beat_px).max(0.0) as f64;

    // ---- lanes background + grid
    let g = ui.painter_at(lanes);
    g.rect_filled(lanes, 0.0, LANE_BG);
    let bars = p.bars_in(beat_of(lanes.left()), beat_of(lanes.right()));
    for (i, &(top, row_h)) in rows.iter().enumerate() {
        if row_h <= 0.0 {
            continue;
        }
        let y = lanes.top() + top - scroll_y;
        let row = Rect::from_min_size(pos2(lanes.left(), y), vec2(lanes.width(), row_h));
        if v.track_selected(p, i) {
            g.rect_filled(row, 0.0, LANE_SEL);
        }
        if p.tracks[i].kind == TrackKind::Folder {
            g.rect_filled(row, 0.0, Color32::from_white_alpha(10));
        }
        // A stack's lane shows a band over the span its tracks use, named at both ends.
        if p.tracks[i].is_stack_parent() {
            if let Some((from, to)) = stack_band(p, i) {
                let band = Rect::from_min_max(
                    pos2(x_of(from), row.top() + 3.0),
                    pos2(x_of(to), row.bottom() - 3.0),
                )
                .intersect(lanes);
                if band.width() > 0.0 && band.height() > 0.0 {
                    g.rect_filled(band, 3.0, STACK_BAND);
                    let name = p.tracks[i].name.as_str();
                    g.text(
                        pos2(band.left() + 5.0, band.center().y),
                        Align2::LEFT_CENTER,
                        name,
                        FontId::proportional(11.0),
                        Color32::WHITE,
                    );
                    g.text(
                        pos2(band.right() - 5.0, band.center().y),
                        Align2::RIGHT_CENTER,
                        name,
                        FontId::proportional(11.0),
                        Color32::WHITE,
                    );
                }
            }
        }
        g.line_segment(
            [row.left_bottom(), row.right_bottom()],
            Stroke::new(1.0, Color32::from_gray(0x22)),
        );
    }
    for bar in bars.iter().filter(|_| s.view.grid) {
        let x = x_of(bar.start);
        g.line_segment(
            [pos2(x, lanes.top()), pos2(x, lanes.bottom())],
            Stroke::new(1.0, Color32::from_gray(0x38)),
        );
        if beat_px * bar.unit as f32 >= 14.0 {
            for k in 1..bar.num {
                let xb = x_of(bar.start + k as f64 * bar.unit);
                g.line_segment(
                    [pos2(xb, lanes.top()), pos2(xb, lanes.bottom())],
                    Stroke::new(1.0, Color32::from_gray(0x30)),
                );
            }
        }
    }

    // Click on an empty lane: select that track, deselect regions.
    // Drags on empty lanes are for the Pencil; regions are drawn over the lanes and take their
    // own drags.
    let lane_resp = ui.interact(lanes, id("lanes"), Sense::click_and_drag());
    let mut picked: Option<CtxAction> = None;
    if lane_resp.clicked() || context_click(&lane_resp) {
        let at = lane_resp.interact_pointer_pos();
        let row = at.and_then(|pt| row_at(&rows, pt.y - lanes.top() + scroll_y));
        let bar = at
            .filter(|_| context_click(&lane_resp))
            .map(|pt| bar_of(p, beat_of(pt.x)));
        click_lane(p, v, row, bar);
    }
    // Double-click on an empty stretch of a Drummer track: a Drummer region there, as in Logic.
    if lane_resp.double_clicked() {
        if let Some(pt) = lane_resp.interact_pointer_pos() {
            if let Some(row) = row_at(&rows, pt.y - lanes.top() + scroll_y) {
                add_drummer_region(p, v, row, beat_of(pt.x));
            }
        }
    }
    context_menu(&lane_resp, |ui| {
        ctx_items(ui, lane_menu(p, v.lane_menu), &mut picked);
    });

    // ---- regions
    let grid = Grid::new(p, v, beat_px, beat_of(lanes.left()));
    let snap_pos = move |b: f64| -> f64 { grid.snap(b) };
    // The tool in hand for the rest of the frame: Command swaps in the Command-click tool.
    let picked_tool = v.tool;
    v.tool = crate::tracks_tools::in_hand(ui, v);
    if crate::tracks_tools::takes_up_automation(&mut v.tools, v.tool)
        && s.auto_lanes.shown.is_none()
    {
        s.auto_lanes.shown = Some(crate::automation_lanes::LaneKind::Track);
    }
    if v.tool == TrackTool::Zoom {
        crate::tracks_tools::zoom(ui, v, lanes);
    }
    let mut pending = None;
    // Waterline, the Marquee tool: a drag in the lanes selects a stretch of time on some tracks.
    if v.tool == TrackTool::Marquee {
        let (pressed, down, shift) = ui.input(|i| {
            (
                i.pointer.primary_pressed(),
                i.pointer.primary_down(),
                i.modifiers.shift,
            )
        });
        let pos = ui.input(|i| i.pointer.interact_pos());
        let corner = |pt: egui::Pos2| {
            row_at(&rows, pt.y - lanes.top() + scroll_y).map(|row| (snap_pos(beat_of(pt.x)), row))
        };
        if let (true, Some(pt)) = (pressed, pos.filter(|pt| lanes.contains(*pt))) {
            if let Some(at) = corner(pt) {
                v.marquee.begin(at, shift);
            }
        } else if let (true, Some(pt)) = (down && v.marquee.anchor.is_some(), pos) {
            if let Some(at) = corner(pt) {
                v.marquee.drag(at);
            }
        }
        if !down && v.marquee.anchor.is_some() {
            v.marquee.end();
        }
    }
    // The marquee, drawn over the regions.
    if let Some(r) = v.marquee.active() {
        if let (Some(&(top, _)), Some(&(last_top, last_h))) = (
            rows.get(r.first),
            rows.get(r.last.min(rows.len().saturating_sub(1))),
        ) {
            let box_ = Rect::from_min_max(
                pos2(x_of(r.start), lanes.top() + top - scroll_y),
                pos2(x_of(r.end), lanes.top() + last_top + last_h - scroll_y),
            );
            let over = Painter::new(
                ui.ctx().clone(),
                egui::LayerId::new(egui::Order::Foreground, id("marquee")),
                lanes,
            );
            over.rect_filled(
                box_,
                0.0,
                Color32::from_rgba_unmultiplied(110, 170, 255, 40),
            );
            over.rect_stroke(
                box_,
                0.0,
                Stroke::new(1.5, Color32::from_rgb(110, 170, 255)),
                egui::StrokeKind::Inside,
            );
        }
    }
    let mut moved = false;
    // Pencil tool (Logic: draw a MIDI region): a click on an empty stretch of a MIDI track
    // makes a region one bar long; a drag sets its length, both snapped as the grid is.
    if v.tool == TrackTool::Pencil {
        if lane_resp.drag_started() || lane_resp.clicked() {
            if let Some(pt) = lane_resp.interact_pointer_pos() {
                if let Some(row) =
                    row_at(&rows, pt.y - lanes.top() + scroll_y).filter(|&row| pencil_takes(p, row))
                {
                    let at = snap_pos(beat_of(pt.x).max(0.0));
                    let click = lane_resp.clicked();
                    if pencil_press(p, v, row, at, click) && click {
                        moved = true;
                    }
                }
            }
        }
        if let (true, true, Some(pt)) = (
            v.pencil_drag.is_some(),
            lane_resp.dragged(),
            lane_resp.interact_pointer_pos(),
        ) {
            pencil_to(p, v, snap_pos(beat_of(pt.x).max(0.0)));
            moved = true;
        }
        if lane_resp.drag_stopped() {
            v.pencil_drag = None;
            moved = true;
        }
    }
    // The Solo tool lets go: the song is heard whole again.
    if let Some(was) = v.spotlight_was {
        if !ui.input(|i| i.pointer.primary_down()) {
            v.spotlight_was = None;
            crate::spotlight::end(p, was);
        }
    }
    for (ti, &(top, row_h)) in rows.iter().enumerate() {
        if row_h <= 0.0 {
            continue;
        }
        let y = lanes.top() + top - scroll_y;
        if y + row_h < lanes.top() || y > lanes.bottom() {
            continue;
        }
        let base_h = row_h - take_rows_height(&p.tracks[ti]);
        crate::track_alternatives::show(ui, &g, p, ti, (lanes, y + row_h), &x_of);
        for ri in 0..p.tracks[ti].regions.len() {
            let start_beat = p.region_start_beats(&p.tracks[ti].regions[ri]);
            let len_beats = p.region_len_beats(&p.tracks[ti].regions[ri]);
            let full = Rect::from_min_max(
                pos2(x_of(start_beat), y + 1.0),
                pos2(x_of(start_beat + len_beats), y + base_h - 1.0),
            );
            let span = Span {
                left: full.left(),
                width: full.width(),
            };
            let rr = full.intersect(lanes);
            if rr.width() <= 0.0 || rr.height() <= 0.0 {
                continue;
            }
            let resp = ui.interact(rr, id(("region", ti, ri)), Sense::click_and_drag());

            // Eddy: the loop's repeats, and the handle that drags them out of the region's right
            // edge (its upper half). The song changes when the drag ends.
            crate::eddy::draw_repeats(&g, p, (ti, ri), full, &x_of);
            if crate::eddy::handle(
                ui,
                p,
                (ti, ri),
                full,
                lanes,
                id(("region_loop", ti, ri)),
                &x_of,
                &beat_of,
                &snap_pos,
            ) {
                moved = true;
            }
            if crate::tracks_tools::rename_field(ui, p, v, (ti, ri), full) {
                moved = true;
            }
            'pointer: {
                // The Marquee tool works on time, not on regions: they are not clicked or dragged.
                if v.tool == TrackTool::Marquee {
                    break 'pointer;
                }
                // The Solo tool: pressing on a region plays it alone from there until let go. It
                // selects and moves nothing.
                if v.tool == TrackTool::Solo {
                    let pressed = ui.input(|i| i.pointer.primary_pressed());
                    if let (true, true, Some(pt), None) = (
                        pressed,
                        resp.hovered(),
                        ui.input(|i| i.pointer.hover_pos()),
                        v.spotlight_was,
                    ) {
                        v.spotlight_was = crate::spotlight::begin(p, (ti, ri), beat_of(pt.x));
                    }
                    break 'pointer;
                }
                let tool_takes = crate::tracks_tools::region(
                    ui,
                    p,
                    v,
                    &mut s.status,
                    &crate::tracks_tools::Ctx {
                        tool: v.tool,
                        at: (ti, ri),
                        resp: &resp,
                        full,
                        beat_of: &beat_of,
                        snap: &snap_pos,
                    },
                    &mut pending,
                    &mut moved,
                );
                if tool_takes {
                    break 'pointer;
                }
                // Shift or Command click adds to the selection (or takes the region out of it). A
                // plain click or drag on a region that is selected keeps the whole selection.
                if resp.clicked() {
                    let extend = ui.input(|i| i.modifiers.shift || i.modifiers.command);
                    click_region(p, v, (ti, ri), extend);
                } else if resp.drag_started() || context_click(&resp) {
                    grab_region(p, v, (ti, ri));
                }
                if resp.double_clicked() {
                    if p.tracks[ti].kind != TrackKind::Audio {
                        s.bottom = Bottom::PianoRoll;
                    } else if v.tool != TrackTool::Fade {
                        if p.tracks[ti].regions[ri]
                            .audio
                            .as_ref()
                            .is_some_and(|a| a.flex.is_none())
                        {
                            s.bottom = crate::Bottom::Pane(crate::editor_pane::Pane::AudioEditor);
                        } else if let Some(pt) = resp.interact_pointer_pos() {
                            if let Some(message) = flex_double_click(p, (ti, ri), span, pt.x) {
                                s.status = Some(tr(message).into());
                                moved = true;
                            }
                        }
                    }
                }
                let fade_tool = v.tool == TrackTool::Fade && p.tracks[ti].kind == TrackKind::Audio;
                // A Flex marker under the pointer: grabbing it stretches the sound; it does not
                // move the region (Logic's Flex Time).
                let flex_hover = if fade_tool {
                    None
                } else {
                    ui.input(|i| i.pointer.hover_pos())
                        .and_then(|pt| flex_marker_under(p, (ti, ri), span, pt.x))
                };
                if flex_hover.is_some() && resp.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
                }
                let flex_hit = if fade_tool {
                    None
                } else {
                    ui.input(|i| i.pointer.press_origin())
                        .or_else(|| resp.interact_pointer_pos())
                        .and_then(|pt| flex_marker_under(p, (ti, ri), span, pt.x))
                };
                if let (Some((marker, secs)), true) = (flex_hit, resp.drag_started()) {
                    v.flex_drag = Some((ti, ri, marker, secs));
                    s.flex.marker_dragging = true;
                }
                let flex_own = v
                    .flex_drag
                    .is_some_and(|(dt, dr, _, _)| (dt, dr) == (ti, ri));
                if flex_own {
                    // The dragged marker follows the pointer; the sound is made on release.
                    if let (true, Some((_, _, marker, secs)), Some(pt)) =
                        (resp.dragged(), v.flex_drag, resp.interact_pointer_pos())
                    {
                        drag_flex_marker(p, (ti, ri), (marker, secs), span, pt.x);
                    }
                    if resp.drag_stopped() {
                        v.flex_drag = None;
                        s.flex.marker_dragging = false;
                        moved = true;
                    }
                } else if fade_tool {
                    // The Fade tool: the left half of the region gets a fade in, the right half a
                    // fade out, as long as the pointer is dragged (in 1/16 notes, as the Inspector).
                    let (alt, reshape) =
                        ui.input(|i| (i.modifiers.alt, i.modifiers.ctrl && i.modifiers.shift));
                    // Option-click removes the fade (or the crossfade) under the pointer.
                    if resp.clicked() && alt {
                        if let Some(pt) = resp.interact_pointer_pos() {
                            if crate::ebbtide::remove_at(p, (ti, ri), beat_of(pt.x)) {
                                moved = true;
                            }
                        }
                    }
                    if resp.drag_started() {
                        if let Some(pt) = resp.interact_pointer_pos() {
                            let at = (beat_of(pt.x), pt.y);
                            fade_press(p, v, (ti, ri), at, reshape, alt);
                        }
                    }
                    if let (true, Some(pt)) = (resp.dragged(), resp.interact_pointer_pos()) {
                        fade_to(p, v, (ti, ri), (beat_of(pt.x), pt.y));
                    }
                    if resp.drag_stopped() {
                        fade_end(v);
                        moved = true;
                    }
                } else {
                    if resp.drag_started() {
                        let beat = resp
                            .interact_pointer_pos()
                            .map_or(start_beat + v.grab_beats, |pt| beat_of(pt.x));
                        begin_move(p, v, (ti, ri), beat);
                    }
                    if let (true, Some(pt)) = (resp.dragged(), resp.interact_pointer_pos()) {
                        move_to(p, v, (ti, ri), beat_of(pt.x), &snap_pos);
                    }
                    if resp.drag_stopped() {
                        end_move(p, v, (ti, ri));
                        moved = true;
                    }
                }
            }
            let folder_open = p.tracks[ti].regions[ri].folder.as_ref().map(|f| f.open);
            let shown = v.shot_menu == Some((ti, Some(ri)));
            crate::widgets::context_menu_shown(&resp, shown, |ui| {
                ctx_items(ui, region_menu(p, ti, ri), &mut picked);
            });
            let selected = v.is_selected(ti, ri);
            if folder_open.is_some() {
                // The triangle opens and closes the folder; the rows of an opened one are
                // swiped to pick which take plays where.
                let tri = ui.interact(
                    folder_toggle_rect(full).intersect(lanes),
                    id(("take_toggle", ti, ri)),
                    Sense::click(),
                );
                if tri.clicked() {
                    picked = Some(CtxAction::ToggleTakeFolder(ti, ri));
                    v.select_only(ti, ri);
                }
                if folder_open == Some(true) {
                    let n = p.tracks[ti].regions[ri]
                        .folder
                        .as_ref()
                        .map_or(0, |f| f.takes.len());
                    for take in 0..n {
                        let row = take_row_rect(full, n, take).intersect(lanes);
                        if row.width() <= 0.0 || row.height() <= 0.0 {
                            continue;
                        }
                        let resp = ui.interact(
                            row,
                            id(("take_row", ti, ri, take)),
                            Sense::click_and_drag(),
                        );
                        if p.tracks[ti]
                            .regions
                            .get(ri)
                            .is_none_or(|r| r.folder.is_none())
                        {
                            continue;
                        }
                        let grab =
                            |pt: egui::Pos2| snap_pos((beat_of(pt.x) - start_beat).max(0.0)) as f32;
                        if resp.drag_started() {
                            if let Some(pt) = resp.interact_pointer_pos() {
                                swipe_begin(p, v, (ti, ri), grab(pt));
                            }
                        }
                        if let (true, Some(pt)) = (resp.dragged(), resp.interact_pointer_pos()) {
                            swipe_to(p, v, (ti, ri), take, grab(pt));
                        }
                        let mut picked_take = resp.drag_stopped();
                        if resp.drag_stopped() {
                            v.swipe = None;
                        }
                        if resp.clicked() {
                            // A click picks the whole take.
                            pick_take(p, (ti, ri), take);
                            picked_take = true;
                        }
                        if picked_take {
                            // The sound of an audio comp is made when the swipe is done.
                            s.status = crate::audio_takes::apply(p, ti, ri);
                            moved = true;
                        }
                    }
                }
                if let Some(folder) = p.tracks[ti].regions[ri].folder.as_ref() {
                    draw_take_folder(
                        &g,
                        full,
                        &p.tracks[ti],
                        &p.tracks[ti].regions[ri],
                        folder,
                        beat_px,
                        selected,
                        silenced_by_solo(p, ti),
                    );
                    continue;
                }
            }
            let tr = &p.tracks[ti];
            draw_region(
                &g,
                rr,
                full,
                tr,
                &tr.regions[ri],
                p.effective_fades(ti, ri),
                beat_px,
                selected,
                rec_targets.contains(&(ti, ri)),
                silenced_by_solo(p, ti),
                v.tools.wave_factor(WAVE_ZOOM),
                fake_seed(ti, ri),
            );
        }
    }
    if let Some(change) = pending {
        moved |= crate::tracks_tools::apply(change, p, v, &mut s.status);
    }
    if moved {
        p.song_rev += 1;
    }
    // Track or region automation over the tracks (View > Show Track/Region Automation).
    if s.auto_lanes.shown.is_some() {
        let bands: Vec<(usize, Rect)> = rows
            .iter()
            .enumerate()
            .filter(|(_, &(_, h))| h > 0.0)
            .map(|(i, &(top, h))| {
                let y = lanes.top() + top - scroll_y;
                let bottom = y + h - take_rows_height(&p.tracks[i]) - 1.0;
                let head = y + 1.0 + 14.0f32.min(h * 0.4);
                (
                    i,
                    Rect::from_min_max(pos2(lanes.left(), head), pos2(lanes.right(), bottom)),
                )
            })
            .collect();
        s.auto_lanes.tool = match s.tracks.tool {
            TrackTool::AutomationSelect => crate::automation_select::LaneTool::Select,
            TrackTool::AutomationCurve => crate::automation_select::LaneTool::Curve,
            _ => crate::automation_select::LaneTool::Pointer,
        };
        crate::automation_lanes::show(ui, p, &mut s.auto_lanes, lanes, &bands, &x_of, &beat_of);
    }
    s.tracks.tool = picked_tool;

    // Drawn after the lanes, so the drop outline shows over the regions.
    crate::loops::drop_zone(ui, p, s, lanes, &rows, scroll_y, beat_of);

    crate::global_tracks::show(
        ui,
        p,
        s,
        Rect::from_min_max(pos2(area.left(), tracks_y), pos2(headers.right(), tracks_y)),
        Rect::from_min_max(pos2(lanes.left(), tracks_y), pos2(area.right(), tracks_y)),
        ruler_y + ruler_h,
        x_of,
        beat_of,
        &snap_pos,
    );
    let v = &mut s.tracks;

    // ---- headers
    let gh = ui.painter_at(headers);
    gh.rect_filled(headers, 0.0, Color32::from_gray(0x3a));
    for (i, &(top, row_h)) in rows.iter().enumerate() {
        if row_h <= 0.0 || header_w <= 0.0 {
            continue;
        }
        let y = headers.top() + top - scroll_y;
        if y + row_h < headers.top() || y > headers.bottom() {
            continue;
        }
        let hdr = Rect::from_min_size(pos2(headers.left(), y), vec2(HEADER_W, row_h));
        let peaks = meters.tracks.get(i).copied().unwrap_or((0.0, 0.0));
        let silenced = silenced_by_solo(p, i);
        let state = HeaderState {
            peaks,
            silenced,
            picked: v.track_extra.contains(&i),
        };
        let resp = header(ui, &gh, p, i, hdr, state);
        // Shift and Command keep the other selected tracks; a right-click on an unselected
        // track selects it alone, as Logic does.
        if resp.clicked() && !crate::widgets::context_click(&resp) {
            let m = ui.input(|k| k.modifiers);
            v.click_track(p, i, m.shift, m.command);
        } else if crate::widgets::context_click(&resp) && !v.track_selected(p, i) {
            v.click_track(p, i, false, false);
        }
        let shown = v.shot_menu == Some((i, None));
        crate::widgets::context_menu_shown(&resp, shown, |ui| {
            ctx_items(ui, track_menu(p, v, i), &mut picked);
        });
    }
    if let Some(action) = picked {
        if let Some(CtxAction::ShowSpectrogram(t, r)) = apply_ctx(action, p, s, lanes.width()) {
            crate::lookout_ui::open(p, s, t, r);
        }
    }
    let v = &mut s.tracks;

    // ---- individual track height: drag the lower edge of a track (header or lane), as in
    // Logic. Registered after headers and regions so the edge wins over them.
    let edges = Rect::from_min_max(pos2(headers.left(), lanes.top()), lanes.right_bottom());
    for (i, &(top, row_h)) in rows.iter().enumerate() {
        if row_h <= 0.0 {
            continue;
        }
        let bottom = lanes.top() + top + row_h - scroll_y;
        if bottom < edges.top() || bottom > edges.bottom() {
            continue;
        }
        let edge = Rect::from_min_max(
            pos2(edges.left(), bottom - RESIZE_GRIP),
            pos2(edges.right(), bottom + RESIZE_GRIP),
        )
        .intersect(edges);
        let resp = ui
            .interact(edge, id(("track_edge", i)), Sense::drag())
            .on_hover_cursor(egui::CursorIcon::ResizeVertical);
        if resp.dragged() {
            if let Some(pt) = resp.interact_pointer_pos() {
                set_track_height(p, v, i, pt.y - (bottom - row_h));
            }
        }
        if resp.double_clicked() {
            if let Some(t) = p.tracks.get_mut(i) {
                t.height = 1.0;
            }
        }
    }
    gh.line_segment(
        [headers.right_top(), headers.right_bottom()],
        Stroke::new(1.0, Color32::from_gray(0x22)),
    );

    // ---- corner above the headers: "+" (new track), duplicate track, global tracks
    if ruler_h > 0.0 && header_w > 0.0 {
        let gc = ui.painter_at(corner);
        gc.rect_filled(corner, 0.0, Color32::from_gray(0x3a));
        gc.line_segment(
            [corner.left_bottom(), corner.right_bottom()],
            Stroke::new(1.0, Color32::from_gray(0x24)),
        );
        let plus = Rect::from_center_size(
            pos2(corner.left() + 18.0, corner.center().y),
            vec2(24.0, 18.0),
        );
        let pr = ui.interact(plus, id("plus"), Sense::click());
        gc.rect_filled(
            plus,
            4.0,
            if pr.hovered() {
                Color32::from_gray(0x66)
            } else {
                BTN_BG
            },
        );
        gc.line_segment(
            [
                plus.center() + vec2(-5.0, 0.0),
                plus.center() + vec2(5.0, 0.0),
            ],
            stroke(TEXT),
        );
        gc.line_segment(
            [
                plus.center() + vec2(0.0, -5.0),
                plus.center() + vec2(0.0, 5.0),
            ],
            stroke(TEXT),
        );
        if pr.clicked() {
            s.new_track.open();
        }
        let dup = Rect::from_center_size(
            pos2(plus.right() + 18.0, corner.center().y),
            vec2(24.0, 18.0),
        );
        let dr = ui.interact(dup, id("dup"), Sense::click());
        let dup_bg = if dr.hovered() {
            Color32::from_gray(0x66)
        } else {
            BTN_BG
        };
        gc.rect_filled(dup, 4.0, dup_bg);
        gc.rect_stroke(
            Rect::from_center_size(dup.center() + vec2(1.5, -1.5), vec2(8.0, 7.0)),
            1.0,
            stroke(TEXT),
            StrokeKind::Middle,
        );
        gc.rect_filled(
            Rect::from_center_size(dup.center() + vec2(-1.5, 1.5), vec2(8.0, 7.0)),
            1.0,
            dup_bg,
        );
        gc.rect_stroke(
            Rect::from_center_size(dup.center() + vec2(-1.5, 1.5), vec2(8.0, 7.0)),
            1.0,
            stroke(TEXT),
            StrokeKind::Middle,
        );
        if dr.clicked() {
            prowave_studio::track_dialogs::duplicate_selected_track(p);
        }
        let gt = Rect::from_center_size(
            pos2(corner.right() - 18.0, corner.center().y),
            vec2(24.0, 18.0),
        );
        let gtr = ui
            .interact(gt, id("global_tracks"), Sense::click())
            .on_hover_text(tr("Show Global Tracks"));
        let shown = crate::global_tracks::any(s);
        gc.rect_filled(
            gt,
            4.0,
            if gtr.hovered() {
                Color32::from_gray(0x66)
            } else if shown {
                BTN_BG
            } else {
                Color32::TRANSPARENT
            },
        );
        let ink = if shown { TEXT } else { TEXT_DIM };
        gc.rect_stroke(
            Rect::from_center_size(gt.center(), vec2(14.0, 10.0)),
            1.5,
            stroke(ink),
            StrokeKind::Middle,
        );
        gc.line_segment(
            [
                gt.center() + vec2(-7.0, -1.5),
                gt.center() + vec2(7.0, -1.5),
            ],
            stroke(ink),
        );
        if gtr.clicked() {
            crate::global_tracks::toggle(s);
        }
    }
    let v = &mut s.tracks;

    // ---- ruler
    if ruler_h > 0.0 {
        let gr = ui.painter_at(ruler);
        gr.rect_filled(ruler, 0.0, RULER_BG);
        gr.line_segment(
            [ruler.left_bottom(), ruler.right_bottom()],
            Stroke::new(1.0, Color32::from_gray(0x24)),
        );
        // The stretch of the ruler over the selected region turns gold, as in Logic.
        let selection = v
            .selected
            .and_then(|(t, r)| p.tracks.get(t)?.regions.get(r))
            .map(|r| (p.region_start_beats(r), p.region_end_beats(r)));
        if let Some((start, end)) = selection {
            let band = Rect::from_min_max(
                pos2(x_of(start).max(ruler.left()), ruler.top()),
                pos2(x_of(end).min(ruler.right()), ruler.bottom()),
            );
            if band.width() > 0.0 {
                gr.rect_filled(band, 0.0, RULER_SELECTION);
                gr.line_segment(
                    [band.left_bottom(), band.right_bottom()],
                    Stroke::new(1.0, RULER_SELECTION_EDGE),
                );
            }
        }
        if p.cycle {
            let band = Rect::from_min_max(
                pos2(x_of(p.cycle_start), ruler.top() + 2.0),
                pos2(x_of(p.cycle_end), ruler.bottom() - 1.0),
            );
            gr.rect_filled(band, 2.0, CYCLE);
        }
        // Bar numbers thin out when zoomed out; beats, then divisions, get lines and numbers when
        // zoomed in (see `ruler_marks`).
        let measure = |text: &str, size: f32| {
            gr.layout_no_wrap(text.to_owned(), FontId::proportional(size), TEXT)
                .size()
                .x
        };
        for mark in ruler_marks(&bars, beat_px, &measure) {
            let x = x_of(mark.beat);
            if x < ruler.left() - 1.0 || x > ruler.right() + 1.0 {
                continue;
            }
            let beat = mark.beat;
            let in_cycle = p.cycle && beat >= p.cycle_start && beat < p.cycle_end;
            let in_selection = selection.is_some_and(|(s0, s1)| beat >= s0 && beat < s1);
            let col = if in_cycle {
                Color32::from_gray(0x2a)
            } else if in_selection {
                Color32::WHITE
            } else {
                TEXT
            };
            // (top of the line, line strength, font size, number strength)
            let (top, line, font, text) = match (mark.level, mark.label.is_some()) {
                (MarkLevel::Bar, true) => (ruler.top() + 4.0, 0.7, BAR_FONT, 1.0),
                (MarkLevel::Bar, false) => (ruler.bottom() - 7.0, 0.6, BAR_FONT, 1.0),
                (MarkLevel::Beat, true) => (ruler.bottom() - 9.0, 0.5, BEAT_FONT, 0.75),
                (MarkLevel::Beat, false) => (ruler.bottom() - 4.0, 0.45, BEAT_FONT, 0.75),
                (MarkLevel::Division, true) => (ruler.bottom() - 6.0, 0.4, DIVISION_FONT, 0.55),
                (MarkLevel::Division, false) => (ruler.bottom() - 2.5, 0.35, DIVISION_FONT, 0.55),
            };
            gr.line_segment(
                [pos2(x, top), pos2(x, ruler.bottom())],
                Stroke::new(1.0, col.gamma_multiply(line)),
            );
            if let Some(label) = mark.label {
                gr.text(
                    pos2(x + 3.0, ruler.top() + 4.0 + (BAR_FONT - font) * 0.5),
                    Align2::LEFT_TOP,
                    label,
                    FontId::proportional(font),
                    col.gamma_multiply(text),
                );
            }
        }
        // Upper half: the cycle area (Whirlpool). Lower half: locate.
        let upper = Rect::from_min_max(ruler.min, pos2(ruler.right(), ruler.center().y));
        let lower = Rect::from_min_max(pos2(ruler.left(), ruler.center().y), ruler.max);
        crate::whirlpool::interact(ui, p, upper, &x_of, &beat_of, &snap_pos);
        let low = ui.interact(lower, id("ruler_locate"), Sense::click_and_drag());
        if let Some(pt) = low.interact_pointer_pos() {
            if low.clicked() || low.dragged() {
                p.position_beats = beat_of(pt.x);
            }
        }
        crate::punch::ruler(ui, &gr, p, lower, &x_of, &beat_of, &snap_pos);
        if s.view.markers {
            crate::view_options::ruler_markers(ui, &gr, p, ruler, x_of);
        }
    }

    // ---- playhead
    let px = x_of(p.position_beats);
    // Grab the playhead's head in the ruler and drag it anywhere in the song (back to the
    // start, past the end of the view, ...). Registered after the ruler so the head wins over
    // the cycle area; kept alive while dragging even when the head leaves the view.
    let head_id = id("playhead_head");
    let visible = px >= lanes.left() && px <= lanes.right();
    if visible || ui.ctx().is_being_dragged(head_id) {
        let grab = Rect::from_min_max(
            pos2(px - PLAYHEAD_GRAB, ruler.top()),
            pos2(px + PLAYHEAD_GRAB, ruler.bottom()),
        );
        let resp = ui
            .interact(grab, head_id, Sense::drag())
            .on_hover_cursor(egui::CursorIcon::ResizeHorizontal);
        if resp.dragged() {
            if let Some(pt) = resp.interact_pointer_pos() {
                p.position_beats = playhead_beat(pt.x, lanes.left(), scroll_x, beat_px);
            }
        }
    }
    if visible {
        let (line_c, head_c, edge_c) = playhead_colors(p.recording);
        let gp = ui.painter_at(Rect::from_min_max(ruler.min, area.max));
        gp.line_segment(
            [pos2(px, ruler.top() + 6.0), pos2(px, area.bottom())],
            Stroke::new(1.0, line_c),
        );
        let head = vec![
            pos2(px - 6.0, ruler.top() + 2.0),
            pos2(px + 6.0, ruler.top() + 2.0),
            pos2(px + 6.0, ruler.top() + 9.0),
            pos2(px, ruler.top() + 15.0),
            pos2(px - 6.0, ruler.top() + 9.0),
        ];
        if ruler_h > 0.0 {
            gp.add(Shape::convex_polygon(
                head,
                head_c,
                Stroke::new(1.0, edge_c),
            ));
        }
    }
}

#[cfg(test)]
mod row_tests {
    use super::*;

    #[test]
    fn volume_slider_round_trips_and_puts_unity_two_thirds_up() {
        assert_eq!(db_to_slider(0.0), SLIDER_UNITY);
        assert_eq!(db_to_slider(-60.0), 0.0);
        assert_eq!(db_to_slider(6.0), 1.0);
        for db in [-60.0, -30.0, -12.5, -0.1, 0.0, 2.0, 6.0] {
            assert!((slider_to_db(db_to_slider(db)) - db).abs() < 1e-3, "{db}");
        }
    }

    #[test]
    fn the_toolbar_drops_its_least_used_items_first_when_narrow() {
        let all = SNAP_W + DRAG_W + TOOLS_W + WAVE_W;
        let f = fit_toolbar(all);
        assert!(f.snap && f.drag && f.tools && f.wave);
        let f = fit_toolbar(all - 1.0);
        assert!(
            f.snap && f.drag && f.tools && !f.wave,
            "waveform buttons go first"
        );
        let f = fit_toolbar(SNAP_W + DRAG_W);
        assert!(f.snap && f.drag && !f.tools && !f.wave);
        let f = fit_toolbar(SNAP_W);
        assert!(f.snap && !f.drag);
        assert_eq!(
            fit_toolbar(-50.0),
            ToolbarFit {
                snap: false,
                drag: false,
                tools: false,
                wave: false
            }
        );
    }

    #[test]
    fn fake_waveforms_are_tied_to_the_region_not_the_screen() {
        // Same place in the region, same height, however the view is scrolled.
        assert_eq!(fake_level(7, 3.25), fake_level(7, 3.25));
        let levels: Vec<f32> = (0..64).map(|k| fake_level(7, k as f32 / 16.0)).collect();
        assert!(levels.iter().all(|l| (0.0..=1.0).contains(l)));
        assert!(
            levels.windows(2).any(|w| w[0] != w[1]),
            "the waveform varies"
        );
        assert_ne!(
            fake_level(5, 1.0),
            fake_level(6, 1.0),
            "each track has its own"
        );
    }

    #[test]
    fn rows_follow_each_tracks_height() {
        let mut p = Project::demo();
        p.tracks.truncate(3);
        p.tracks[1].height = 2.0;
        p.tracks[2].height = 0.5;
        let rows = row_layout(&p, 56.0);
        assert_eq!(rows, vec![(0.0, 56.0), (56.0, 112.0), (168.0, 28.0)]);
        assert_eq!(row_at(&rows, 0.0), Some(0));
        assert_eq!(row_at(&rows, 167.9), Some(1));
        assert_eq!(row_at(&rows, 168.0), Some(2));
        assert_eq!(row_at(&rows, 196.0), None);
        assert_eq!(row_at(&rows, -1.0), None);
    }

    #[test]
    fn the_tracks_of_a_folded_folder_take_no_room() {
        let mut p = Project::demo();
        p.tracks.truncate(4);
        let folder = p.create_track_stack(&[1], false); // wraps track 1: [t0, F, t1, t2, t3]
        assert_eq!(folder, Some(1));
        let open = row_layout(&p, 56.0);
        assert_eq!(open.len(), 5);
        assert!(open.iter().all(|&(_, h)| h == 56.0));

        p.tracks[1].folded = true;
        let folded = row_layout(&p, 56.0);
        assert_eq!(folded[2].1, 0.0, "the wrapped track is hidden");
        assert_eq!(
            folded[3],
            (112.0, 56.0),
            "the next track moves up under the folder"
        );
        assert_eq!(row_at(&folded, 100.0), Some(1));
        assert_eq!(row_at(&folded, 112.0), Some(3), "hidden rows are never hit");
    }

    #[test]
    fn dragging_the_playhead_follows_the_pointer_and_stops_at_the_start() {
        // Lanes start at x = 100, scrolled by 50 px, 20 px per beat.
        assert_eq!(playhead_beat(150.0, 100.0, 50.0, 20.0), 5.0);
        assert_eq!(playhead_beat(100.0, 100.0, 0.0, 20.0), 0.0);
        // Dragged left of the lanes: pinned to the beginning of the song.
        assert_eq!(playhead_beat(20.0, 100.0, 0.0, 20.0), 0.0);
    }

    #[test]
    fn solo_silences_every_other_track_until_released() {
        let mut p = Project::demo();
        assert!((0..p.tracks.len()).all(|i| !silenced_by_solo(&p, i)));
        p.tracks[2].solo = true;
        assert!(!silenced_by_solo(&p, 2));
        assert!((0..p.tracks.len())
            .filter(|&i| i != 2)
            .all(|i| silenced_by_solo(&p, i)));
        // Soloing a second track adds it to what plays.
        p.tracks[4].solo = true;
        assert!(!silenced_by_solo(&p, 4) && silenced_by_solo(&p, 0));
        p.tracks[2].solo = false;
        p.tracks[4].solo = false;
        assert!((0..p.tracks.len()).all(|i| !silenced_by_solo(&p, i)));
    }

    #[test]
    fn beat_snap_follows_the_signature_beat() {
        // 4/4: a beat is a quarter note, as before.
        assert_eq!(snap_step(Snap::Beat, 20.0, 4.0, 1.0), 1.0);
        assert_eq!(snap_step(Snap::Smart, 20.0, 4.0, 1.0), 1.0);
        assert_eq!(snap_step(Snap::Bar, 20.0, 4.0, 1.0), 4.0);
        // 6/8: a beat is an eighth (0.5 quarter notes), a bar 3 quarter notes.
        assert_eq!(snap_step(Snap::Beat, 20.0, 3.0, 0.5), 0.5);
        assert_eq!(snap_step(Snap::Bar, 20.0, 3.0, 0.5), 3.0);
        // Smart snaps to eighths once an eighth is at least 12 px wide, else to bars.
        assert_eq!(snap_step(Snap::Smart, 24.0, 3.0, 0.5), 0.5);
        assert_eq!(snap_step(Snap::Smart, 20.0, 3.0, 0.5), 3.0);
        // Divisions are 16th notes in any signature.
        assert_eq!(snap_step(Snap::Division, 20.0, 3.0, 0.5), 0.25);
        assert_eq!(snap_step(Snap::Smart, 60.0, 3.0, 0.5), 0.25);
    }

    /// A 0.5 s mono 16-bit 44.1 kHz WAV: a square wave at `amp` (0..1), or silence for 0.
    fn write_square_wav(path: &std::path::Path, amp: f32) {
        let n = 22_050u32;
        let mut b = Vec::new();
        b.extend_from_slice(b"RIFF");
        b.extend_from_slice(&(36 + n * 2).to_le_bytes());
        b.extend_from_slice(b"WAVEfmt ");
        b.extend_from_slice(&16u32.to_le_bytes());
        b.extend_from_slice(&1u16.to_le_bytes());
        b.extend_from_slice(&1u16.to_le_bytes());
        b.extend_from_slice(&44_100u32.to_le_bytes());
        b.extend_from_slice(&88_200u32.to_le_bytes());
        b.extend_from_slice(&2u16.to_le_bytes());
        b.extend_from_slice(&16u16.to_le_bytes());
        b.extend_from_slice(b"data");
        b.extend_from_slice(&(n * 2).to_le_bytes());
        for i in 0..n {
            let s = if (i / 50) % 2 == 0 { amp } else { -amp };
            b.extend_from_slice(&((s * 32767.0) as i16).to_le_bytes());
        }
        std::fs::write(path, b).unwrap();
    }

    /// Runs `poll_normalize` until the scan is over (it reads the file on another thread).
    fn wait_for_normalize(p: &mut Project, s: &mut UiState) {
        let waker = Waker::default();
        let began = web_time::Instant::now();
        while !s.tracks.normalize_jobs.is_empty() {
            assert!(began.elapsed().as_secs() < 10, "the scan never finished");
            poll_normalize(&waker, p, s);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }

    fn project_with_wav(amp: f32) -> (Project, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let wav = dir.path().join("take.wav");
        write_square_wav(&wav, amp);
        let mut p = Project::empty();
        crate::import::import_audio(&mut p, &wav, &Waker::default()).unwrap();
        (p, dir)
    }

    #[test]
    fn normalize_reads_the_file_in_the_background_and_sets_the_gain() {
        let (mut p, _dir) = project_with_wav(0.25);
        let (t, mut s) = (p.tracks.len() - 1, UiState::new());
        start_normalize(&p, &mut s, t, 0);
        assert_eq!(s.tracks.normalize_jobs.len(), 1);
        assert_eq!(s.status.as_deref(), Some("Normalizing…"));
        start_normalize(&p, &mut s, t, 0);
        assert_eq!(s.tracks.normalize_jobs.len(), 1, "one scan per region");
        wait_for_normalize(&mut p, &mut s);
        // A peak of 0.25 needs +12.04 dB to reach full scale.
        let gain = p.tracks[t].regions[0].params.gain_db;
        assert!((gain - 12.04).abs() < 0.05, "gain {gain}");
        assert_eq!(s.status, None, "the message goes away when it is done");
    }

    #[test]
    fn normalize_reports_silence_and_regions_without_audio() {
        let (mut p, _dir) = project_with_wav(0.0);
        let (t, mut s) = (p.tracks.len() - 1, UiState::new());
        start_normalize(&p, &mut s, t, 0);
        wait_for_normalize(&mut p, &mut s);
        assert_eq!(p.tracks[t].regions[0].params.gain_db, 0.0);
        assert_eq!(s.status.as_deref(), Some("Normalize: the region is silent"));
        // A MIDI region has nothing to scan.
        let mut s = UiState::new();
        start_normalize(&Project::demo(), &mut s, 0, 0);
        assert!(s.tracks.normalize_jobs.is_empty());
        assert_eq!(
            s.status.as_deref(),
            Some("Normalize: this region has no recorded audio")
        );
    }

    #[test]
    fn a_scan_for_a_region_that_has_gone_changes_nothing() {
        let (mut p, _dir) = project_with_wav(0.25);
        let (t, mut s) = (p.tracks.len() - 1, UiState::new());
        start_normalize(&p, &mut s, t, 0);
        // The user deletes the region while the file is being read.
        p.tracks[t].regions.clear();
        wait_for_normalize(&mut p, &mut s);
        assert!(p.tracks[t].regions.is_empty());
        assert_eq!(s.status, None);
    }

    /// Runs one frame of the Tracks area with `events` and returns nothing: the project and
    /// the UI state are changed in place, as the app does each frame.
    fn run_tracks_frame(
        ctx: &egui::Context,
        p: &mut Project,
        s: &mut UiState,
        meters: &crate::mixer::Meters,
        events: Vec<egui::Event>,
    ) {
        let raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1600.0, 900.0))),
            events,
            ..Default::default()
        };
        let mut out = ctx.run_ui(raw, |ui| show(ui, p, s, meters));
        out.textures_delta.clear();
    }

    #[test]
    fn the_pencil_draws_a_midi_region_by_click_and_drag_in_the_tracks_area() {
        use egui::{Event, PointerButton};
        let mut p = Project::empty();
        p.tracks.clear();
        let ti = p.add_track(TrackKind::Instrument);
        let mut s = UiState::new();
        s.tracks.tool = TrackTool::Pencil;
        let meters = crate::mixer::Meters::default();
        let ctx = egui::Context::default();
        // The first track's lane: its top is the top of the lanes (56 points down), and a bar is
        // 62 points wide from the lanes' left edge (340 points).
        let lane_y = 76.0;
        let bar_x = |bar: f32| 340.0 + bar * 62.0 + 4.0;
        let press = |pos: Pos2, pressed: bool| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };

        run_tracks_frame(&ctx, &mut p, &mut s, &meters, vec![]);

        // A click on empty lane space: one bar long, from where the pointer is.
        let click = pos2(bar_x(2.0), lane_y);
        run_tracks_frame(
            &ctx,
            &mut p,
            &mut s,
            &meters,
            vec![Event::PointerMoved(click)],
        );
        run_tracks_frame(&ctx, &mut p, &mut s, &meters, vec![press(click, true)]);
        run_tracks_frame(&ctx, &mut p, &mut s, &meters, vec![press(click, false)]);
        let regions = &p.tracks[ti].regions;
        assert_eq!(regions.len(), 1, "a click adds one region");
        assert_eq!(regions[0].len_bars, 1.0, "a click makes a one-bar region");
        assert!(
            regions[0].notes.is_empty(),
            "the region is empty, ready to draw in"
        );
        let clicked_start = regions[0].start_bar;
        assert!(
            (clicked_start - 3.0).abs() < 0.5,
            "starts where clicked: {clicked_start}"
        );

        // A drag across empty lane space further along: the region grows with the pointer.
        let (from, to) = (pos2(bar_x(6.0), lane_y), pos2(bar_x(9.0), lane_y));
        run_tracks_frame(
            &ctx,
            &mut p,
            &mut s,
            &meters,
            vec![Event::PointerMoved(from)],
        );
        run_tracks_frame(&ctx, &mut p, &mut s, &meters, vec![press(from, true)]);
        run_tracks_frame(
            &ctx,
            &mut p,
            &mut s,
            &meters,
            vec![Event::PointerMoved(pos2(from.x + 10.0, lane_y))],
        );
        run_tracks_frame(&ctx, &mut p, &mut s, &meters, vec![Event::PointerMoved(to)]);
        run_tracks_frame(&ctx, &mut p, &mut s, &meters, vec![press(to, false)]);
        let regions = &p.tracks[ti].regions;
        assert_eq!(regions.len(), 2, "the drag adds a second region");
        let dragged = &regions[1];
        assert!(
            dragged.len_bars > 2.0,
            "the drag sets the length: {}",
            dragged.len_bars
        );
        assert!(
            dragged.start_bar > regions[0].start_bar,
            "the drag starts later"
        );
        assert!(s.tracks.pencil_drag.is_none(), "the drag is finished");
    }

    #[test]
    fn the_tool_menu_lists_the_tools_in_logics_order() {
        assert_eq!(TrackTool::MENU[0].name(), "Pointer Tool");
        assert_eq!(TrackTool::MENU[1], TrackTool::Pencil);
        assert_eq!(TrackTool::MENU[9], TrackTool::Fade);
        assert_eq!(TrackTool::MENU[12], TrackTool::Marquee);
    }

    #[test]
    fn reverse_region_tells_the_engine_to_rebuild_the_song() {
        let (mut p, _dir) = project_with_wav(0.5);
        let mut s = UiState::new();
        let (ti, ri) = p
            .tracks
            .iter()
            .enumerate()
            .find_map(|(ti, t)| {
                t.regions
                    .iter()
                    .position(|r| r.audio.is_some())
                    .map(|ri| (ti, ri))
            })
            .expect("the imported audio region");
        let rev = p.song_rev;
        apply_ctx(CtxAction::ToggleReverse(ti, ri), &mut p, &mut s, 1000.0);
        assert!(p.tracks[ti].regions[ri].params.reverse);
        assert_ne!(p.song_rev, rev, "the engine must hear the reversed clip");
        apply_ctx(CtxAction::ToggleReverse(ti, ri), &mut p, &mut s, 1000.0);
        assert!(
            !p.tracks[ti].regions[ri].params.reverse,
            "a second pick turns it off"
        );
    }

    #[test]
    fn the_fade_tool_measures_from_the_edge_in_sixteenths() {
        // A region from beat 8, 4 beats long.
        assert_eq!(fade_for_drag(9.0, 8.0, 4.0, true), 1.0);
        assert_eq!(
            fade_for_drag(9.1, 8.0, 4.0, true),
            1.0,
            "snaps to 1/16 notes"
        );
        assert_eq!(fade_for_drag(9.2, 8.0, 4.0, true), 1.25);
        assert_eq!(fade_for_drag(11.0, 8.0, 4.0, false), 1.0, "from the end");
        assert_eq!(
            fade_for_drag(7.0, 8.0, 4.0, true),
            0.0,
            "not before the start"
        );
        assert_eq!(
            fade_for_drag(13.0, 8.0, 4.0, false),
            0.0,
            "not past the end"
        );
        assert_eq!(
            fade_for_drag(30.0, 8.0, 4.0, true),
            4.0,
            "not longer than the region"
        );
        assert_eq!(fade_for_drag(-5.0, 8.0, 4.0, false), 4.0);
    }
}

#[cfg(test)]
mod selection_tests {
    use super::*;

    #[test]
    fn shift_click_adds_and_takes_out_and_the_primary_is_always_selected() {
        let mut v = TracksView::default();
        v.toggle(0, 0);
        assert_eq!(v.selected, Some((0, 0)), "the first one is primary");
        v.toggle(1, 2);
        v.toggle(0, 1);
        assert_eq!(v.selection(), vec![(0, 0), (0, 1), (1, 2)]);
        // Taking the primary out makes the most recent one primary.
        v.toggle(0, 0);
        assert_eq!(v.selected, Some((0, 1)));
        assert_eq!(v.selection(), vec![(0, 1), (1, 2)]);
        v.toggle(0, 1);
        v.toggle(1, 2);
        assert_eq!(v.selected, None);
        assert!(v.selection().is_empty());
    }

    #[test]
    fn a_click_inside_a_selection_makes_that_region_primary_and_keeps_the_rest() {
        let mut v = TracksView::default();
        v.select_many(&[(0, 0), (0, 1), (1, 0)]);
        v.make_primary(1, 0);
        assert_eq!(v.selected, Some((1, 0)));
        assert_eq!(v.selection(), vec![(0, 0), (0, 1), (1, 0)]);
        // A region that is not selected is ignored here (the caller selects it alone instead).
        v.make_primary(5, 5);
        assert_eq!(v.selected, Some((1, 0)));
    }

    #[test]
    fn select_many_keeps_the_first_as_primary_and_drops_repeats() {
        let mut v = TracksView::default();
        v.select_many(&[(2, 1), (0, 0), (2, 1)]);
        assert_eq!(v.selected, Some((2, 1)));
        assert_eq!(v.extra, vec![(0, 0)]);
        v.select_many(&[]);
        assert!(v.selected.is_none() && v.extra.is_empty());
    }

    #[test]
    fn select_all_selects_every_region_of_every_track() {
        let mut p = Project::demo();
        let count: usize = p.tracks.iter().map(|t| t.regions.len()).sum();
        let mut v = TracksView::default();
        v.select_all(&p);
        assert_eq!(v.selection().len(), count);
        assert!(count > 1, "the demo project has several regions");
        // An empty project selects nothing.
        p.tracks.iter_mut().for_each(|t| t.regions.clear());
        v.select_all(&p);
        assert!(v.selected.is_none());
    }

    #[test]
    fn prune_forgets_regions_that_are_gone() {
        let mut p = Project::demo();
        let mut v = TracksView::default();
        v.select_many(&[(0, 0), (1, 0), (99, 0)]);
        v.prune(&p);
        assert_eq!(
            v.selection(),
            vec![(0, 0), (1, 0)],
            "track 99 does not exist"
        );
        // The primary one goes: another selected region takes its place.
        p.tracks[0].regions.clear();
        v.prune(&p);
        assert_eq!(v.selected, Some((1, 0)));
        assert!(v.extra.is_empty());
    }

    #[test]
    fn a_selected_region_is_drawn_as_selected() {
        let mut v = TracksView::default();
        v.select_many(&[(0, 1), (2, 0)]);
        assert!(v.is_selected(0, 1) && v.is_selected(2, 0));
        assert!(!v.is_selected(0, 0));
    }

    /// Four instrument tracks named a, b, c, d.
    fn four() -> crate::model::Project {
        let mut p = crate::model::Project::empty();
        p.tracks = ["a", "b", "c", "d"]
            .iter()
            .map(|n| crate::model::Track::new(*n, crate::model::TrackKind::Instrument))
            .collect();
        p
    }

    #[test]
    fn track_selection_by_click_shift_and_command() {
        let mut p = four();
        let mut v = TracksView::default();
        v.click_track(&mut p, 1, false, false);
        assert_eq!((p.selected_track, v.selected_tracks(&p)), (1, vec![1]));
        v.click_track(&mut p, 3, true, false);
        assert_eq!(
            v.selected_tracks(&p),
            vec![1, 2, 3],
            "Shift selects the range"
        );
        v.click_track(&mut p, 2, false, true);
        assert_eq!(v.selected_tracks(&p), vec![1, 3], "Command takes one out");
        v.click_track(&mut p, 0, false, true);
        assert_eq!(v.selected_tracks(&p), vec![0, 1, 3], "Command adds one");
        v.click_track(&mut p, 0, false, false);
        assert_eq!(
            v.selected_tracks(&p),
            vec![0],
            "a plain click selects one track"
        );
    }

    #[test]
    fn a_stack_is_made_from_the_selected_tracks_in_order() {
        let mut p = four();
        let mut v = TracksView::default();
        v.click_track(&mut p, 0, false, false);
        v.click_track(&mut p, 3, false, true);
        let picked = v.selected_tracks(&p);
        assert_eq!(picked, [0, 3]);
        p.create_track_stack(&picked, false);
        assert_eq!(
            p.tracks.iter().map(|t| t.name.as_str()).collect::<Vec<_>>(),
            ["Folder 1", "a", "d", "b", "c"]
        );
    }
}

#[cfg(test)]
mod flex_marker_tests {
    use super::*;
    use crate::model::{AudioRegion, RegionParams};
    use crate::ui_test::Harness;
    use egui::PointerButton;
    use prowave_engine::{AudioFile, FlexMode, WarpPoint};
    use std::sync::{Arc, OnceLock};

    /// A project with one audio track: a two-second sound on a two-bar region at bar 1, with
    /// Flex Time on and one marker halfway (one second in).
    fn project_with_marker() -> Project {
        let mut p = Project::empty();
        p.tracks.clear();
        let mut track = Track::new("Audio 1", TrackKind::Audio);
        let file = AudioFile {
            path: "drums.wav".into(),
            sample_rate: 44_100,
            frames: 88_200,
            channels: 2,
        };
        let mut flex = crate::flex_edit::FlexEdit::new(file.clone(), FlexMode::Rhythmic);
        flex.markers = vec![WarpPoint { src: 1.0, dst: 1.0 }];
        track.regions.push(Region {
            name: "drums".into(),
            start_bar: 1.0,
            len_bars: 2.0,
            notes: Vec::new(),
            controls: Vec::new(),
            folder: None,
            audio: Some(AudioRegion {
                flex: Some(flex),
                ..AudioRegion::whole(file, Arc::new(OnceLock::new()))
            }),
            params: RegionParams::default(),
            generated: None,
            aria: None,
            ..Default::default()
        });
        p.tracks.push(track);
        p
    }

    #[test]
    fn a_flex_marker_follows_the_pointer_and_leaves_the_region_alone() {
        let mut p = project_with_marker();
        let mut s = UiState::new();
        let mut h = Harness::new(1200.0, 600.0);
        let meters = crate::mixer::Meters::default();
        for _ in 0..2 {
            h.frame(vec![], |ui| show(ui, &mut p, &mut s, &meters));
        }
        // The lanes start at x 340 (the track headers); at the default zoom a bar is 62
        // points wide, so the two-bar region runs to x 464 and the marker is halfway, at 402.
        let marker = pos2(402.0, 84.0);
        h.drag(
            &[marker, marker + vec2(15.0, 0.0), marker + vec2(30.0, 0.0)],
            PointerButton::Primary,
            |ui| show(ui, &mut p, &mut s, &meters),
        );
        let region = &p.tracks[0].regions[0];
        let flex = region.audio.as_ref().unwrap().flex.as_ref().unwrap();
        assert_eq!(flex.markers.len(), 1);
        assert_eq!(flex.markers[0].src, 1.0, "the recording moment stays put");
        let dst = flex.markers[0].dst;
        assert!((dst - 1.484).abs() < 0.02, "moved to {dst} seconds");
        assert_eq!(region.start_bar, 1.0, "the region itself does not move");
    }

    #[test]
    fn a_second_drag_and_a_double_click_use_the_result_length() {
        let mut p = project_with_marker();
        let mut s = UiState::new();
        let mut h = Harness::new(1200.0, 600.0);
        let meters = crate::mixer::Meters::default();
        for _ in 0..2 {
            h.frame(vec![], |ui| show(ui, &mut p, &mut s, &meters));
        }
        // The region runs from x 340 to 464 (two bars at the default zoom).
        let (left, width) = (340.0, 124.0);
        let marker = pos2(left + width / 2.0, 84.0);
        h.drag(
            &[marker, marker + vec2(10.0, 0.0)],
            PointerButton::Primary,
            |ui| show(ui, &mut p, &mut s, &meters),
        );
        let (first, length) = {
            let f = p.tracks[0].regions[0]
                .audio
                .as_ref()
                .unwrap()
                .flex
                .as_ref()
                .unwrap();
            (f.markers[0].dst, f.length())
        };
        assert!((first - 1.161).abs() < 0.02, "moved to {first}");
        assert!((length - 2.161).abs() < 0.02, "result is {length} s long");

        // The marker is drawn on the result's scale now. Grabbing it there and dragging
        // again must move it, not the region.
        let at = pos2(left + (first / length) as f32 * width, 84.0);
        for _ in 0..2 {
            h.frame(vec![], |ui| show(ui, &mut p, &mut s, &meters));
        }
        h.drag(&[at, at + vec2(10.0, 0.0)], PointerButton::Primary, |ui| {
            show(ui, &mut p, &mut s, &meters)
        });
        let (second, length) = {
            let f = p.tracks[0].regions[0]
                .audio
                .as_ref()
                .unwrap()
                .flex
                .as_ref()
                .unwrap();
            (f.markers[0].dst, f.length())
        };
        assert!(second > first + 0.1, "{second} after {first}");
        assert_eq!(p.tracks[0].regions[0].start_bar, 1.0);

        // A double-click maps by the new length: half a second into the result.
        let spot = pos2(left + (0.5 / length) as f32 * width, 84.0);
        for _ in 0..30 {
            h.frame(vec![], |ui| show(ui, &mut p, &mut s, &meters));
        }
        for _ in 0..2 {
            h.click(spot, |ui| show(ui, &mut p, &mut s, &meters));
        }
        let f = p.tracks[0].regions[0]
            .audio
            .as_ref()
            .unwrap()
            .flex
            .as_ref()
            .unwrap();
        assert!(
            f.markers.iter().any(|m| (m.dst - 0.5).abs() < 0.02),
            "no marker at half a second: {:?}",
            f.markers.iter().map(|m| m.dst).collect::<Vec<_>>()
        );
    }

    #[test]
    fn a_double_click_adds_a_flex_marker_and_another_removes_it() {
        let mut p = project_with_marker();
        let mut s = UiState::new();
        let mut h = Harness::new(1200.0, 600.0);
        let meters = crate::mixer::Meters::default();
        for _ in 0..2 {
            h.frame(vec![], |ui| show(ui, &mut p, &mut s, &meters));
        }
        // A quarter into the region (half a second), away from the marker at one second.
        let empty = pos2(371.0, 84.0);
        for _ in 0..2 {
            h.click(empty, |ui| show(ui, &mut p, &mut s, &meters));
        }
        let flex = p.tracks[0].regions[0]
            .audio
            .as_ref()
            .unwrap()
            .flex
            .as_ref()
            .unwrap();
        assert_eq!(flex.markers.len(), 2, "a marker was added");
        let added = flex
            .markers
            .iter()
            .find(|m| (m.dst - 0.5).abs() < 0.02)
            .expect("the new marker at half a second");
        assert_eq!(added.src, added.dst, "nothing is moved by adding it");
        // Long enough that the next two clicks are a new double-click.
        for _ in 0..30 {
            h.frame(vec![], |ui| show(ui, &mut p, &mut s, &meters));
        }
        // The same double-click on the marker takes it out.
        for _ in 0..2 {
            h.click(empty, |ui| show(ui, &mut p, &mut s, &meters));
        }
        let flex = p.tracks[0].regions[0]
            .audio
            .as_ref()
            .unwrap()
            .flex
            .as_ref()
            .unwrap();
        assert_eq!(flex.markers.len(), 1, "the marker was removed");
    }
}

#[cfg(test)]
mod waveform_scale_tests {
    use super::display_amp;

    #[test]
    fn silence_stays_flat_and_full_scale_stays_full_height() {
        assert_eq!(display_amp(0.0), 0.0);
        assert!((display_amp(1.0) - 1.0).abs() < 1e-6);
        assert!((display_amp(-1.0) + 1.0).abs() < 1e-6);
    }

    #[test]
    fn a_quiet_recording_is_drawn_tall_enough_to_see() {
        // A microphone that peaks at 0.05 used to be 5 % of the height (a flat line).
        assert!(display_amp(0.05) > 0.25, "{}", display_amp(0.05));
        assert!(display_amp(0.2) > 0.5);
        // Still in order: louder is taller, and the curve is symmetric.
        let mut last = 0.0;
        for i in 1..=100 {
            let v = display_amp(i as f32 / 100.0);
            assert!(v > last);
            last = v;
        }
        assert_eq!(display_amp(-0.3), -display_amp(0.3));
    }

    #[test]
    fn bad_values_draw_as_silence_and_boosted_regions_stay_finite() {
        assert_eq!(display_amp(f32::NAN), 0.0);
        assert_eq!(display_amp(f32::INFINITY), 0.0);
        assert!(display_amp(100.0).is_finite() && display_amp(100.0) > 1.0);
    }
}

#[cfg(test)]
mod tool_menu_tests {
    use super::*;
    use crate::i18n::{tr_in, Lang};
    use crate::mixer::Meters;
    use crate::ui_test::Harness;
    use egui::{Event, Key};

    #[test]
    fn the_tool_menu_lists_logics_seventeen_tools_in_its_order() {
        let names: Vec<&str> = TrackTool::MENU.iter().map(|t| t.name()).collect();
        assert_eq!(
            names,
            [
                "Pointer Tool",
                "Pencil Tool",
                "Eraser Tool",
                "Text Tool",
                "Scissors Tool",
                "Glue Tool",
                "Solo Tool",
                "Mute Tool",
                "Zoom Tool",
                "Fade Tool",
                "Automation Select Tool",
                "Automation Curve Tool",
                "Marquee Tool",
                "Flex Tool",
                "Gain Tool",
                "Slide Tool",
                "Rotate Tool",
            ]
        );
    }

    #[test]
    fn the_french_menu_has_logics_names() {
        let french: Vec<&str> = TrackTool::MENU
            .iter()
            .map(|t| tr_in(Lang::Fr, t.name()))
            .collect();
        assert_eq!(
            french,
            [
                "Outil Pointeur",
                "Outil Crayon",
                "Outil Gomme",
                "Outil Texte",
                "Outil Ciseaux",
                "Outil Relier",
                "Outil Solo",
                "Outil Mute",
                "Outil Zoom",
                "Outil Fondu",
                "Outil Sélection d’automation",
                "Outil Courbe d’automation",
                "Outil Sélecteur",
                "Outil Flex",
                "Outil Gain",
                "Outil Coulisser",
                "Outil Pivoter",
            ]
        );
    }

    /// The Tracks area drawn for one frame with `events`.
    fn run(h: &mut Harness, p: &mut Project, s: &mut UiState, events: Vec<Event>) {
        let meters = Meters::default();
        h.frame(events, |ui| show(ui, p, s, &meters));
    }

    /// Clicks the middle of the widget `key` as the last frame drew it.
    fn click_widget(h: &mut Harness, p: &mut Project, s: &mut UiState, key: egui::Id) {
        let at = h
            .ctx
            .read_response(key)
            .expect("the widget was drawn by the last frame")
            .rect
            .center();
        let meters = Meters::default();
        h.click(at, |ui| show(ui, p, s, &meters));
    }

    /// Opens the tool menu with a click on its button and lets it draw its rows.
    fn open_tool_menu(h: &mut Harness, p: &mut Project, s: &mut UiState) {
        let meters = Meters::default();
        for _ in 0..2 {
            run(h, p, s, vec![]);
        }
        click_widget(h, p, s, id("tool_l"));
        for _ in 0..2 {
            h.frame(vec![], |ui| show(ui, p, s, &meters));
        }
    }

    #[test]
    fn a_click_on_a_row_picks_that_tool_and_closes_the_menu() {
        let (mut p, mut s) = (Project::empty(), UiState::new());
        let mut h = Harness::new(1200.0, 600.0);
        assert_eq!(s.tracks.tool, TrackTool::Pointer);
        open_tool_menu(&mut h, &mut p, &mut s);
        click_widget(&mut h, &mut p, &mut s, id(("tool_row", "Fade Tool")));
        run(&mut h, &mut p, &mut s, vec![]);
        assert_eq!(s.tracks.tool, TrackTool::Fade);
        let button = h.ctx.read_response(id("tool_l")).expect("the button");
        assert!(
            !egui::Popup::is_id_open(&h.ctx, egui::Popup::default_response_id(&button)),
            "the menu closes once a tool is picked"
        );
    }

    /// The middle of the lane of track `t`'s region at beat `beat`, as the last frame drew it.
    fn region_point(h: &Harness, t: usize, r: usize, share: f32) -> egui::Pos2 {
        let rect = h
            .ctx
            .read_response(id(("region", t, r)))
            .expect("the region was drawn")
            .rect;
        egui::pos2(rect.left() + rect.width() * share, rect.center().y)
    }

    fn one_midi_region() -> (Project, UiState, usize) {
        let mut p = Project::empty();
        let t = p.add_track(TrackKind::Instrument);
        p.add_midi_region(t, 1.0, 4.0).expect("a region");
        (p, UiState::new(), t)
    }

    fn click_at(h: &mut Harness, p: &mut Project, s: &mut UiState, at: egui::Pos2) {
        let meters = Meters::default();
        h.click(at, |ui| show(ui, p, s, &meters));
    }

    #[test]
    fn the_mute_scissors_glue_and_eraser_tools_act_on_the_clicked_region() {
        let (mut p, mut s, t) = one_midi_region();
        let mut h = Harness::new(1200.0, 600.0);
        for _ in 0..2 {
            run(&mut h, &mut p, &mut s, vec![]);
        }
        s.tracks.tool = TrackTool::Mute;
        let at = region_point(&h, t, 0, 0.5);
        click_at(&mut h, &mut p, &mut s, at);
        assert!(p.tracks[t].regions[0].params.mute);
        click_at(&mut h, &mut p, &mut s, at);
        assert!(!p.tracks[t].regions[0].params.mute);

        s.tracks.tool = TrackTool::Scissors;
        click_at(&mut h, &mut p, &mut s, at);
        assert_eq!(p.tracks[t].regions.len(), 2);
        assert_eq!(p.tracks[t].regions[1].start_bar, 3.0);

        s.tracks.tool = TrackTool::Glue;
        run(&mut h, &mut p, &mut s, vec![]);
        let at = region_point(&h, t, 0, 0.5);
        click_at(&mut h, &mut p, &mut s, at);
        assert_eq!(p.tracks[t].regions.len(), 1);
        assert_eq!(p.tracks[t].regions[0].len_bars, 4.0);

        s.tracks.tool = TrackTool::Eraser;
        run(&mut h, &mut p, &mut s, vec![]);
        let at = region_point(&h, t, 0, 0.5);
        click_at(&mut h, &mut p, &mut s, at);
        assert!(p.tracks[t].regions.is_empty());
    }

    #[test]
    fn the_text_tool_renames_a_region_and_command_swaps_in_its_tool() {
        let (mut p, mut s, t) = one_midi_region();
        let mut h = Harness::new(1200.0, 600.0);
        for _ in 0..2 {
            run(&mut h, &mut p, &mut s, vec![]);
        }
        // Command-click mutes while the Pointer stays in hand.
        s.tracks.tools.command_tool = Some(TrackTool::Mute);
        h.modifiers = egui::Modifiers::COMMAND;
        let at = region_point(&h, t, 0, 0.5);
        click_at(&mut h, &mut p, &mut s, at);
        h.modifiers = egui::Modifiers::NONE;
        assert!(p.tracks[t].regions[0].params.mute);
        assert_eq!(s.tracks.tool, TrackTool::Pointer);

        s.tracks.tool = TrackTool::Text;
        click_at(&mut h, &mut p, &mut s, at);
        run(&mut h, &mut p, &mut s, vec![]);
        let key = |key| Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        run(&mut h, &mut p, &mut s, vec![key(Key::End)]);
        run(&mut h, &mut p, &mut s, vec![Event::Text(" verse".into())]);
        run(&mut h, &mut p, &mut s, vec![key(Key::Enter)]);
        run(&mut h, &mut p, &mut s, vec![]);
        let name = &p.tracks[t].regions[0].name;
        assert!(name.ends_with(" verse"), "{name}");
    }

    #[test]
    fn escape_closes_the_tool_menu_without_a_pick() {
        let (mut p, mut s) = (Project::empty(), UiState::new());
        let mut h = Harness::new(1200.0, 600.0);
        open_tool_menu(&mut h, &mut p, &mut s);
        let escape = Event::Key {
            key: Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        run(&mut h, &mut p, &mut s, vec![escape]);
        run(&mut h, &mut p, &mut s, vec![]);
        let button = h.ctx.read_response(id("tool_l")).expect("the button");
        assert!(!egui::Popup::is_id_open(
            &h.ctx,
            egui::Popup::default_response_id(&button)
        ));
        assert_eq!(s.tracks.tool, TrackTool::Pointer);
    }
}
