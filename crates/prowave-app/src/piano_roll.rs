//! The interface of [`prowave_studio::piano_roll`].
pub(crate) use prowave_studio::piano_roll::*;

use crate::i18n::{tr, trf};
#[cfg(test)]
use crate::model::TrackKind;
use crate::model::{Project, Track};
use crate::note_edit::{MODES, ROOTS};
use crate::note_select;
use crate::piano_color::NoteColor;
use crate::piano_extras::{self};
use crate::piano_quantize;
use crate::tracks_area::Snap;
use crate::widgets::{
    back_chevron, menu_title, popup_button, slider_h, BLUE, BTN_BG, TEXT, TEXT_DIM,
};
use crate::{egui_edge::ToColor32, UiState};
use crate::{piano_handles, piano_lane};
use egui::{
    pos2, vec2, Align2, Color32, FontId, Painter, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, Ui,
};
use prowave_studio::piano_roll::content::{self, c_label, is_black, Shown, TABS};
use prowave_studio::piano_roll::edit::{self, NoteActions};
use prowave_studio::piano_roll::gesture::Hand;
use prowave_studio::piano_roll::keys::{EditorKey, EDITOR_KEYS};

const TAB_H: f32 = 26.0;
const TOOLBAR_H: f32 = 30.0;
const INSPECTOR_W: f32 = 240.0;
const KEYS_W: f32 = 48.0;
const RULER_H: f32 = 22.0;
const REGION_H: f32 = 18.0;
const SB_H: f32 = 12.0;
const VEL_H: f32 = 72.0;

const PANEL_BG: Color32 = Color32::from_rgb(0x3a, 0x3a, 0x3a);
const TOOLBAR_BG: Color32 = Color32::from_rgb(0x3c, 0x3c, 0x3c);
const ROW_WHITE: Color32 = Color32::from_rgb(26, 26, 26);
const ROW_BLACK: Color32 = Color32::from_rgb(20, 20, 20);
const NOTE_SEL: Color32 = Color32::from_rgb(0xe4, 0xff, 0xb0);
const EGUI: Sizes = Sizes {
    keys_w: KEYS_W,
    ruler_h: RULER_H,
    strip_h: REGION_H,
    bar: SB_H,
    lane_h: VEL_H,
    lane_gap: 4.0,
};

/// A studio rectangle as egui's.
fn rect(a: Area) -> Rect {
    Rect::from_min_max(pos2(a.x, a.y), pos2(a.right(), a.bottom()))
}

pub(crate) fn id(key: impl std::hash::Hash + std::fmt::Debug) -> egui::Id {
    egui::Id::unique(("piano_roll", key))
}

/// The editor tabs; the one for the region on show is lit, the rest are not there yet.
/// Returns the tab clicked (the Piano Roll and the Score switch when `switch` allows).
fn tabs(ui: &Ui, g: &Painter, bar: Rect, active: usize, switch: bool) -> Option<usize> {
    let mut clicked = None;
    g.rect_filled(bar, 0.0, PANEL_BG);
    let tabs = TABS.map(tr);
    let font = FontId::proportional(12.5);
    let widths: Vec<f32> = tabs
        .iter()
        .map(|t| g.layout_no_wrap((*t).into(), font.clone(), TEXT).size().x + 28.0)
        .collect();
    let total: f32 = widths.iter().sum();
    let mut x = bar.center().x - total / 2.0;
    for (i, (t, w)) in tabs.iter().zip(&widths).enumerate() {
        let r = Rect::from_min_size(pos2(x, bar.top() + 3.0), vec2(*w, TAB_H - 6.0));
        if switch && i < 2 {
            let resp = ui.interact(r, egui::Id::unique(("editor_tab", i)), Sense::click());
            if resp.hovered() && i != active {
                g.rect_filled(r, 4.0, Color32::from_white_alpha(14));
            }
            if resp.clicked() {
                clicked = Some(i);
            }
        }
        if i == active {
            g.rect_filled(r, 4.0, BLUE);
            g.text(
                r.center(),
                Align2::CENTER_CENTER,
                *t,
                font.clone(),
                Color32::WHITE,
            );
        } else {
            // The editors that are not there yet are dimmed and inert.
            let live = switch && i < 2;
            g.text(
                r.center(),
                Align2::CENTER_CENTER,
                *t,
                font.clone(),
                if live { TEXT } else { Color32::from_gray(0x7e) },
            );
        }
        x += *w;
    }
    clicked
}

struct Actions {
    notes: NoteActions,
    /// Open the MIDI Transform window, with this preset (or as it was left).
    transform: Option<Option<crate::transform::Preset>>,
    /// Whether there is something to undo / redo, and the one picked in the Edit menu.
    can_undo: bool,
    can_redo: bool,
    undo: Option<crate::undo::UndoCmd>,
}

fn tool_icon(g: &Painter, c: Pos2, tool: Tool, col: Color32) {
    match tool {
        Tool::Pointer => {
            g.add(Shape::line(
                vec![
                    c + vec2(-3.0, -6.0),
                    c + vec2(5.0, 2.0),
                    c + vec2(1.0, 2.5),
                    c + vec2(-1.0, 7.0),
                    c + vec2(-3.0, -6.0),
                ],
                Stroke::new(1.3, col),
            ));
        }
        Tool::Pencil => {
            g.line_segment(
                [c + vec2(5.0, -6.0), c + vec2(-4.0, 3.0)],
                Stroke::new(2.4, col),
            );
            g.add(Shape::convex_polygon(
                vec![
                    c + vec2(-4.0, 3.0),
                    c + vec2(-6.0, 7.0),
                    c + vec2(-2.0, 5.0),
                ],
                col,
                Stroke::NONE,
            ));
        }
        Tool::Brush => {
            g.line_segment(
                [c + vec2(6.0, -7.0), c + vec2(0.0, 0.0)],
                Stroke::new(2.0, col),
            );
            g.circle_filled(c + vec2(-2.0, 3.0), 3.5, col);
        }
        Tool::Velocity => {
            for (k, h) in [4.0, 8.0, 12.0].into_iter().enumerate() {
                let x = c.x - 5.0 + k as f32 * 5.0;
                g.line_segment(
                    [pos2(x, c.y + 6.0), pos2(x, c.y + 6.0 - h)],
                    Stroke::new(2.4, col),
                );
            }
        }
    }
}

fn toolbar(
    ui: &Ui,
    bar: Rect,
    v: &mut PianoView,
    has_sel: bool,
    snap: &mut Snap,
    act: &mut Actions,
    track: Option<(&Track, Option<u8>)>,
) {
    const NS: &str = "piano_toolbar";
    let g = ui.painter_at(bar);
    g.rect_filled(bar, 0.0, TOOLBAR_BG);
    g.line_segment(
        [bar.left_bottom(), bar.right_bottom()],
        Stroke::new(1.0, Color32::from_gray(0x24)),
    );
    let cy = bar.center().y;
    back_chevron(&g, pos2(bar.left() + 16.0, cy));
    let mut x = bar.left() + 32.0;
    let uid = |k: &str| egui::Id::unique((NS, k.to_string()));

    let (edit, w) = menu_title(ui, &g, x, cy, tr("Edit"), uid("Edit"));
    x += w + 2.0;
    egui::Popup::menu(&edit).show(|ui| {
        ui.set_min_width(230.0);
        crate::widgets::undo_items(ui, act.can_undo, act.can_redo, &mut act.undo);
        ui.separator();
        if let Some(command) = note_select::edit_menu(ui, has_sel, !v.clipboard.is_empty()) {
            act.notes.command = Some(command);
        }
        ui.separator();
        if ui
            .add(
                egui::Button::new(tr("Quantize"))
                    .shortcut_text(crate::keys::hint(ui.ctx(), "piano.quantize")),
            )
            .clicked()
        {
            act.notes.quantize = true;
            ui.close();
        }
    });
    let (func, w) = menu_title(ui, &g, x, cy, tr("Functions"), uid("Functions"));
    x += w + 2.0;
    egui::Popup::menu(&func).show(|ui| {
        ui.set_min_width(230.0);
        if ui
            .add_enabled(
                v.scale_root.is_some(),
                egui::Button::new(tr("Scale Quantize")),
            )
            .clicked()
        {
            act.notes.scale = true;
            ui.close();
        }
        ui.separator();
        use crate::transform::Preset;
        for (label, preset) in [
            (tr("MIDI Transform…"), None),
            (tr("Transpose…"), Some(Preset::Transpose)),
            (tr("Legato"), Some(Preset::Legato)),
            (tr("Humanize…"), Some(Preset::Humanize)),
            (tr("Fixed Velocity…"), Some(Preset::FixedVelocity)),
            (tr("Velocity Limiter…"), Some(Preset::VelocityLimiter)),
        ] {
            if ui.button(label).clicked() {
                act.transform = Some(preset);
                ui.close();
            }
        }
        ui.add_enabled_ui(has_sel, |ui| {
            ui.menu_button(tr("Note Repeat"), |ui| {
                for (label, rate) in piano_extras::REPEAT_RATES {
                    if ui.button(tr(label)).clicked() {
                        act.notes.repeat = Some(rate);
                        ui.close();
                    }
                }
            });
            if let Some((t, current)) = track {
                ui.menu_button(tr("Articulation"), |ui| {
                    act.notes.articulation = piano_extras::articulation_menu(ui, t, current);
                });
            }
        });
    });
    let (view, w) = menu_title(ui, &g, x, cy, tr("View"), uid("View"));
    x += w + 14.0;
    egui::Popup::menu(&view).show(|ui| {
        ui.set_min_width(230.0);
        if ui.button(tr("Zoom In")).clicked() {
            v.zoom_in();
            ui.close();
        }
        if ui.button(tr("Zoom Out")).clicked() {
            v.zoom_out();
            ui.close();
        }
        ui.separator();
        if ui.button(tr("Zoom to Fit")).clicked() {
            v.fit = true;
            ui.close();
        }
        ui.separator();
        ui.menu_button(tr("Note Colors"), |ui| {
            for mode in NoteColor::ALL {
                if ui
                    .selectable_label(v.extras.color == mode, tr(mode.label()))
                    .clicked()
                {
                    v.extras.color = mode;
                    ui.close();
                }
            }
        });
        ui.checkbox(&mut v.extras.show_handles, tr("Time Handles"));
        ui.checkbox(&mut v.extras.show_fx, tr("Show MIDI FX Changes"));
    });

    // Tool buttons (shortcuts: Esc, P, B and V).
    for (i, tool) in Tool::ALL.into_iter().enumerate() {
        let r = Rect::from_min_size(pos2(x + i as f32 * 30.0, cy - 10.0), vec2(26.0, 20.0));
        let resp = ui.interact(r, uid(&format!("tool_{i}")), Sense::click());
        let on = v.tool == tool;
        if on {
            g.rect_filled(r, 4.0, BLUE);
        } else if resp.hovered() {
            g.rect_filled(r, 4.0, Color32::from_white_alpha(14));
        }
        tool_icon(&g, r.center(), tool, if on { Color32::WHITE } else { TEXT });
        let resp = resp.on_hover_text(tr(TOOL_NAMES[i]));
        if resp.clicked() {
            v.tool = tool;
        }
    }

    // Right side: zoom sliders, then Snap.
    let hz = Rect::from_min_size(pos2(bar.right() - 76.0, cy - 6.0), vec2(64.0, 12.0));
    if let Some(n) = slider_h(ui, &g, hz, uid("hz"), v.horizontal_zoom(), true) {
        v.set_horizontal_zoom(n);
    }
    let vz = Rect::from_min_size(hz.min - vec2(86.0, 0.0), vec2(54.0, 12.0));
    if let Some(n) = slider_h(ui, &g, vz, uid("vz"), v.vertical_zoom(), true) {
        v.set_vertical_zoom(n);
    }
    let snap_r = Rect::from_min_size(pos2(vz.left() - 190.0, cy - 10.0), vec2(150.0, 20.0));
    let resp = popup_button(ui, &g, snap_r, uid("snap"), snap.label());
    egui::Popup::menu(&resp).show(|ui| {
        for m in Snap::ALL {
            if ui.selectable_label(*snap == m, m.label()).clicked() {
                *snap = m;
                ui.close();
            }
        }
    });
    g.text(
        pos2(snap_r.left() - 6.0, cy),
        Align2::RIGHT_CENTER,
        tr("Snap:"),
        FontId::proportional(12.5),
        TEXT_DIM,
    );
}

pub(crate) fn small_q(ui: &Ui, g: &Painter, r: Rect, key: &str, enabled: bool) -> bool {
    let resp = enabled.then(|| ui.interact(r, id(("q", key)), Sense::click()));
    let hovered = resp.as_ref().is_some_and(|r| r.hovered());
    g.rect_filled(
        r,
        4.0,
        if hovered {
            Color32::from_gray(0x62)
        } else {
            BTN_BG
        },
    );
    g.text(
        r.center(),
        Align2::CENTER_CENTER,
        "Q",
        FontId::proportional(12.0),
        if enabled {
            TEXT
        } else {
            Color32::from_gray(0x78)
        },
    );
    resp.is_some_and(|r| r.clicked())
}

pub fn show(ui: &mut Ui, p: &mut Project, s: &mut UiState) {
    let area = ui.available_rect_before_wrap();
    ui.allocate_rect(area, Sense::hover());
    let g = ui.painter_at(area);
    g.rect_filled(area, 0.0, PANEL_BG);
    let tab_bar = Rect::from_min_size(area.min, vec2(area.width(), TAB_H));
    let shown = content::shown(p, s);
    let (region, active) = (shown.region(), shown.tab());
    if let Some(i) = tabs(ui, &g, tab_bar, active, shown.ordinary()) {
        s.score_tab = i == 1;
    }
    if let (Some((ti, ri)), true) = (region, active == 1) {
        s.piano_focus = ui
            .input(|i| i.pointer.hover_pos())
            .is_some_and(|pt| area.contains(pt));
        let body = Rect::from_min_max(pos2(area.left(), tab_bar.bottom()), area.max);
        crate::score::show(ui, p, s, ti, ri, body);
        return;
    }
    if let Shown::Steps { at: (ti, ri), .. } = shown {
        s.piano_focus = ui
            .input(|i| i.pointer.hover_pos())
            .is_some_and(|pt| area.contains(pt));
        let body = Rect::from_min_max(pos2(area.left(), tab_bar.bottom()), area.max);
        crate::step_editor::show(ui, p, s, ti, ri, body);
        return;
    }
    let bar = Rect::from_min_size(
        pos2(area.left(), tab_bar.bottom()),
        vec2(area.width(), TOOLBAR_H),
    );
    let body = Rect::from_min_max(pos2(area.left(), bar.bottom()), area.max);
    let hovered = ui
        .input(|i| i.pointer.hover_pos())
        .is_some_and(|pt| area.contains(pt));
    s.piano.key_focus |= crate::key_focus::pressed_in(ui, area);
    s.piano_focus = hovered || s.piano.key_focus;

    let has_sel = !s.piano.selected.is_empty();
    let track = region.map(|(t, r)| {
        let art =
            piano_extras::common_articulation(&p.tracks[t].regions[r].notes, &s.piano.selected);
        (&p.tracks[t], art)
    });
    let mut act = Actions {
        notes: NoteActions {
            command: s.piano.command.take(),
            ..NoteActions::default()
        },
        transform: None,
        can_undo: s.can_undo,
        can_redo: s.can_redo,
        undo: None,
    };
    let mut snap = s.tracks.snap;
    toolbar(ui, bar, &mut s.piano, has_sel, &mut snap, &mut act, track);
    s.tracks.snap = snap;
    if let Some(preset) = act.transform {
        s.transform.open_with(preset);
    }
    if act.undo.is_some() {
        s.undo_cmd = act.undo;
    }

    if let Some(message) = shown.message() {
        g.text(
            body.center(),
            Align2::CENTER_CENTER,
            tr(message),
            FontId::proportional(13.0),
            TEXT_DIM,
        );
        return;
    }
    let Some((ti, ri)) = region else {
        return;
    };
    let info = content::Region::new(p, (ti, ri));
    let (bpb, unit, len_beats) = (info.beats_per_bar, info.beat_unit, info.len_beats);
    let region_color = info.color.color32();
    let position = info.position;

    // Layout.
    let insp = Rect::from_min_size(body.min, vec2(INSPECTOR_W, body.height()));
    let editor_min = pos2(insp.right(), body.top());
    let areas = Areas::new(
        Area::new(
            editor_min.x,
            editor_min.y,
            body.right() - editor_min.x,
            body.bottom() - editor_min.y,
        ),
        EGUI,
    );
    let editor = rect(areas.editor);
    let (keys, grid) = (rect(areas.keys), rect(areas.grid));
    let (hbar, vbar) = (rect(areas.hbar), rect(areas.vbar));
    let (vel_rect, vel_label) = (rect(areas.lane), rect(areas.lane_label));
    let (ruler, region_bar) = (rect(areas.ruler), rect(areas.strip));

    let heard_from = s.audition.len();
    let v = &mut s.piano;
    let (down, now) = ui.input(|i| (i.pointer.primary_down(), i.time));
    if release_audition(&mut s.audition, v, down, now) {
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(30));
    }
    let track_u8 = ti.min(u16::MAX as usize) as u16;
    // Centre on the notes when a different region is opened.
    v.open_region((ti, ri), &p.tracks[ti].regions[ri].notes, grid.height());
    v.apply_fit(grid.width(), len_beats);

    // Wheel: vertical scroll; Shift = horizontal; Ctrl/Cmd = horizontal zoom.
    if ui
        .input(|i| i.pointer.hover_pos())
        .is_some_and(|pt| editor.contains(pt))
    {
        let (d, m) = ui.input(|i| (i.smooth_scroll_delta, i.modifiers));
        v.wheel((d.x, d.y), m.command, m.shift);
    }
    v.clamp_down(grid.height());
    let (content_w, content_h) = v.content(grid.width(), len_beats);
    {
        let gs = ui.painter_at(Rect::from_min_max(hbar.min, vbar.max));
        gs.rect_filled(hbar, 0.0, Color32::from_gray(0x2a));
        gs.rect_filled(vbar, 0.0, Color32::from_gray(0x2a));
        let tw = hbar.width();
        let thumb_w = thumb_len(tw, grid.width(), content_w);
        let max_x = (content_w - grid.width()).max(1.0);
        let thumb_x = hbar.left() + (tw - thumb_w) * (v.scroll_x / max_x).clamp(0.0, 1.0);
        let thumb = Rect::from_min_size(
            pos2(thumb_x, hbar.top() + 2.0),
            vec2(thumb_w, hbar.height() - 4.0),
        );
        let r = ui.interact(thumb, id("hthumb"), Sense::drag());
        if r.dragged() {
            v.scroll_x += r.drag_delta().x * max_x / (tw - thumb_w).max(1.0);
        }
        gs.rect_filled(
            thumb,
            4.0,
            Color32::from_gray(if r.hovered() || r.dragged() {
                0x88
            } else {
                0x66
            }),
        );

        let th = vbar.height();
        let thumb_h = thumb_len(th, grid.height(), content_h);
        let max_y = (content_h - grid.height()).max(1.0);
        let thumb_y = vbar.top() + (th - thumb_h) * (v.scroll_y / max_y).clamp(0.0, 1.0);
        let thumb = Rect::from_min_size(
            pos2(vbar.left() + 2.0, thumb_y),
            vec2(vbar.width() - 4.0, thumb_h),
        );
        let r = ui.interact(thumb, id("vthumb"), Sense::drag());
        if r.dragged() {
            v.scroll_y += r.drag_delta().y * max_y / (th - thumb_h).max(1.0);
        }
        gs.rect_filled(
            thumb,
            4.0,
            Color32::from_gray(if r.hovered() || r.dragged() {
                0x88
            } else {
                0x66
            }),
        );
    }
    // While the transport plays or records, the view follows the playhead (see `follow_scroll`).
    v.follow(p.playing || p.recording, position, len_beats, grid.width());
    v.clamp_scroll((grid.width(), grid.height()), len_beats);
    let (beat_px, key_h, scroll_x) = (v.beat_px, v.key_h, v.scroll_x);
    let step = piano_step(s.tracks.snap, beat_px, bpb, unit);
    let geo = Geo::new(areas.grid, v, step);
    let x_of = |beat: f32| geo.x_of(beat);
    let y_of = |pitch: i32| geo.y_of(pitch);
    let bars = info.bar_starts(p, scroll_x / beat_px, (scroll_x + grid.width()) / beat_px);

    // ---- Grid background
    let gg = ui.painter_at(grid);
    gg.rect_filled(grid, 0.0, ROW_WHITE);
    let (bottom_pitch, top_pitch) = geo.pitches();
    for pitch in bottom_pitch..=top_pitch {
        let y = y_of(pitch);
        let row = Rect::from_min_size(pos2(grid.left(), y), vec2(grid.width(), key_h));
        gg.rect_filled(
            row,
            0.0,
            if is_black(pitch) {
                ROW_BLACK
            } else {
                ROW_WHITE
            },
        );
        if pitch % 12 == 0 {
            gg.line_segment(
                [row.left_bottom(), row.right_bottom()],
                Stroke::new(1.0, Color32::from_gray(0x44)),
            );
        }
    }
    let first = (scroll_x / beat_px).floor() as i32;
    let last = ((scroll_x + grid.width()) / beat_px).ceil() as i32;
    let sub = (step < 1.0 && step * beat_px >= 8.0).then_some(step);
    for b in first..=last {
        let bx = x_of(b as f32);
        gg.line_segment(
            [pos2(bx, grid.top()), pos2(bx, grid.bottom())],
            Stroke::new(1.0, Color32::from_gray(0x3a)),
        );
        if let Some(st) = sub {
            let mut k = st;
            while k < 1.0 {
                let sx = x_of(b as f32 + k);
                gg.line_segment(
                    [pos2(sx, grid.top()), pos2(sx, grid.bottom())],
                    Stroke::new(1.0, Color32::from_gray(0x33)),
                );
                k += st;
            }
        }
    }
    for &(rel, _) in &bars {
        let bx = x_of(rel as f32);
        gg.line_segment(
            [pos2(bx, grid.top()), pos2(bx, grid.bottom())],
            Stroke::new(1.0, Color32::from_gray(0x58)),
        );
    }
    // Outside the region: dim.
    let (rx0, rx1) = (x_of(0.0), x_of(len_beats));
    if rx0 > grid.left() {
        gg.rect_filled(
            Rect::from_min_max(grid.min, pos2(rx0.min(grid.right()), grid.bottom())),
            0.0,
            Color32::from_black_alpha(70),
        );
    }
    if rx1 < grid.right() {
        gg.rect_filled(
            Rect::from_min_max(pos2(rx1.max(grid.left()), grid.top()), grid.max),
            0.0,
            Color32::from_black_alpha(70),
        );
    }

    // ---- Piano keys: press to play, drag to glissando
    let kresp = ui.interact(keys, id("keys"), Sense::click_and_drag());
    let fx_notes = if v.extras.show_fx {
        v.extras.fx_notes(p, ti, ri).to_vec()
    } else {
        Vec::new()
    };
    let used = piano_lane::used(&p.tracks[ti].regions[ri].controls);
    let mut hand = Hand {
        notes: &mut p.tracks[ti].regions[ri].notes,
        v: &mut *v,
        out: &mut s.audition,
        track: track_u8,
        geo,
    };
    if kresp.is_pointer_button_down_on() {
        if let Some(pt) = kresp.interact_pointer_pos() {
            hand.key(pt.y);
        }
    }

    // ---- Interaction
    let resp = ui.interact(grid, id("grid"), Sense::click_and_drag());
    let shift = ui.input(|i| i.modifiers.shift);
    // Right-click deletes the note under the pointer.
    let (secondary, hover, down_now) = ui.input(|i| {
        (
            i.pointer.button_pressed(egui::PointerButton::Secondary),
            i.pointer.hover_pos(),
            i.pointer.primary_down(),
        )
    });
    if let Some(pt) = hover.filter(|pt| grid.contains(*pt) && resp.hovered()) {
        if hand.resizes((pt.x, pt.y)) {
            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
        }
        if secondary {
            hand.delete_at((pt.x, pt.y));
        }
    }
    hand.create_follow(hover.map(|pt| (pt.x, pt.y)), down_now);
    if resp.drag_started() {
        let origin = ui.input(|i| i.pointer.press_origin());
        if let Some(pt) = origin.or(resp.interact_pointer_pos()) {
            hand.drag_start((pt.x, pt.y), shift);
        }
    }
    if resp.dragged() {
        if let Some(pt) = resp.interact_pointer_pos() {
            if let Some(vel) = hand.drag_to((pt.x, pt.y)) {
                resp.clone().on_hover_text_at_pointer(vel.to_string());
            }
        }
    }
    if resp.drag_stopped() {
        hand.drag_stop();
    }
    if resp.clicked() {
        if let Some(pt) = resp.interact_pointer_pos() {
            hand.click((pt.x, pt.y), shift, now);
        }
    }
    // ---- The lane under the notes: velocities or a controller.
    let axis = piano_lane::Axis {
        left: grid.left(),
        beat_px,
        scroll_x,
    };
    {
        let region = &mut p.tracks[ti].regions[ri];
        let target = piano_lane::Target {
            notes: &mut region.notes,
            controls: &mut region.controls,
            selected: &mut v.selected,
            len: len_beats,
        };
        let draw_step = step.clamp(1.0 / 32.0, 0.125);
        v.dirty |= piano_lane::edit(
            ui,
            vel_rect,
            axis,
            &mut v.lane,
            target,
            draw_step,
            id("vel_lane"),
        );
    }
    let notes = &mut p.tracks[ti].regions[ri].notes;

    // ---- Keyboard (only while the pointer is over the editor; the keys are in Key Commands)
    if s.piano_focus && !ui.ctx().egui_wants_keyboard_input() {
        act.notes.command = note_select::keys(ui).or(act.notes.command);
        let (mut pitches, mut steps) = (0, 0);
        for (id, key) in EDITOR_KEYS {
            // The Edit commands are taken above, with Copy, Cut and Paste.
            if matches!(key, EditorKey::Note(_)) || !crate::keys::take(ui, id) {
                continue;
            }
            match key {
                EditorKey::Quantize => act.notes.quantize = true,
                EditorKey::Tool(tool) => v.tool = tool,
                EditorKey::Transpose(by) => pitches += by,
                EditorKey::Nudge(by) => steps += by,
                EditorKey::Note(_) => {}
            }
        }
        edit::nudge(v, notes, pitches, steps as f32 * step);
    }

    // ---- Inspector (left): quantize, scale quantize, velocity
    let gi = ui.painter_at(insp);
    gi.rect_filled(insp, 0.0, PANEL_BG);
    gi.line_segment(
        [insp.right_top(), insp.right_bottom()],
        Stroke::new(1.0, Color32::from_gray(0x24)),
    );
    let ix = insp.left() + 12.0;
    let iw = insp.width() - 24.0;
    let mut y = insp.top() + 10.0;
    // Region header: icon, name and track, like Logic's MIDI region inspector.
    let icon = Rect::from_min_size(pos2(ix, y - 2.0), vec2(26.0, 22.0));
    crate::track_icons::draw_icon(&gi, icon, crate::track_icons::IconKind::Note);
    let font = FontId::proportional(12.0);
    let name = crate::mixer::elide(&gi, &info.name, &font, iw - 70.0);
    gi.text(
        pos2(insp.center().x, y + 2.0),
        Align2::CENTER_CENTER,
        name,
        font,
        TEXT,
    );
    let font = FontId::proportional(10.0);
    let on = trf("on Track {}", &[&info.track_name]);
    let sub = crate::mixer::elide(&gi, &on, &font, iw - 70.0);
    gi.text(
        pos2(insp.center().x, y + 16.0),
        Align2::CENTER_CENTER,
        sub,
        font,
        TEXT_DIM,
    );
    let box_r = Rect::from_min_size(pos2(ix + iw - 24.0, y), vec2(24.0, 18.0));
    gi.rect_filled(box_r, 3.0, Color32::from_gray(0x4a));
    gi.rect_stroke(
        Rect::from_center_size(box_r.center(), vec2(10.0, 8.0)),
        1.5,
        Stroke::new(1.0, Color32::from_gray(0xc0)),
        StrokeKind::Inside,
    );
    y += 46.0;

    let asked = piano_quantize::show(
        ui,
        &gi,
        (ix, iw),
        &mut y,
        &mut v.quantize,
        &mut v.extras.flam_ticks,
        &p.groove_templates,
    );
    act.notes.quantize |= asked.quantize;
    act.notes.make_groove = asked.make_groove;
    y += 8.0;
    gi.line_segment(
        [
            pos2(insp.left() + 6.0, y - 8.0),
            pos2(insp.right() - 6.0, y - 8.0),
        ],
        Stroke::new(1.0, Color32::from_gray(0x2c)),
    );

    gi.text(
        pos2(ix, y),
        Align2::LEFT_TOP,
        tr("Scale Quantize"),
        FontId::proportional(11.5),
        TEXT_DIM,
    );
    y += 18.0;
    let root_r = Rect::from_min_size(pos2(ix, y), vec2(70.0, 20.0));
    let root_text = v.scale_root.map_or(tr("Off"), |r| ROOTS[r as usize]);
    let rresp = popup_button(ui, &gi, root_r, id("root_popup"), root_text);
    egui::Popup::menu(&rresp).show(|ui| {
        if ui
            .selectable_label(v.scale_root.is_none(), tr("Off"))
            .clicked()
        {
            v.scale_root = None;
            ui.close();
        }
        for (i, r) in ROOTS.iter().enumerate() {
            if ui
                .selectable_label(v.scale_root == Some(i as u8), *r)
                .clicked()
            {
                v.scale_root = Some(i as u8);
                ui.close();
            }
        }
    });
    let mode_r = Rect::from_min_size(pos2(ix + 76.0, y), vec2(iw - 76.0 - 38.0, 20.0));
    let mresp = popup_button(ui, &gi, mode_r, id("mode_popup"), tr(MODES[v.scale_mode].0));
    egui::Popup::menu(&mresp).show(|ui| {
        for (i, (label, _)) in MODES.iter().enumerate() {
            if ui.selectable_label(v.scale_mode == i, tr(label)).clicked() {
                v.scale_mode = i;
                ui.close();
            }
        }
    });
    if small_q(
        ui,
        &gi,
        Rect::from_min_size(pos2(ix + iw - 30.0, y), vec2(30.0, 20.0)),
        "scale",
        v.scale_root.is_some(),
    ) {
        act.notes.scale = true;
    }
    y += 32.0;
    gi.line_segment(
        [
            pos2(insp.left() + 6.0, y - 10.0),
            pos2(insp.right() - 6.0, y - 10.0),
        ],
        Stroke::new(1.0, Color32::from_gray(0x2c)),
    );

    // Velocity of the selection (average), or the velocity for new notes.
    let vel = edit::shown_velocity(&v.selected, v.new_velocity, notes);
    gi.text(
        pos2(ix, y),
        Align2::LEFT_TOP,
        tr("Velocity"),
        FontId::proportional(11.5),
        TEXT_DIM,
    );
    gi.text(
        pos2(ix + iw, y),
        Align2::RIGHT_TOP,
        format!("{}", vel.round() as i32),
        FontId::proportional(11.5),
        TEXT,
    );
    y += 15.0;
    if let Some(n) = slider_h(
        ui,
        &gi,
        Rect::from_min_size(pos2(ix, y), vec2(iw, 14.0)),
        id("velocity"),
        vel / 127.0,
        true,
    ) {
        let new = (n * 127.0).round().clamp(1.0, 127.0) as u8;
        edit::set_velocity(v, notes, new);
    }

    // Automation / MIDI: what the lane under the notes shows (Note Velocity).
    let ay = insp.bottom() - 112.0;
    if ay > y + 24.0 {
        gi.text(
            pos2(ix, ay),
            Align2::LEFT_TOP,
            tr("Automation/MIDI"),
            FontId::proportional(11.5),
            TEXT_DIM,
        );
        let power = Rect::from_min_size(pos2(ix, ay + 18.0), vec2(26.0, 20.0));
        gi.rect_filled(power, 3.0, Color32::from_rgb(0x2a, 0x5a, 0xb0));
        gi.circle_stroke(power.center(), 5.0, Stroke::new(1.3, Color32::WHITE));
        let region_btn =
            Rect::from_min_size(pos2(ix + 28.0, ay + 18.0), vec2(iw - 28.0 - 34.0, 20.0));
        gi.rect_filled(region_btn, 0.0, BLUE);
        gi.text(
            region_btn.center(),
            Align2::CENTER_CENTER,
            tr("Region"),
            FontId::proportional(11.5),
            Color32::WHITE,
        );
        let curve = Rect::from_min_size(pos2(ix + iw - 30.0, ay + 18.0), vec2(30.0, 20.0));
        gi.rect_filled(curve, 3.0, Color32::from_gray(0x4a));
        let box_r = Rect::from_min_size(pos2(ix, ay + 42.0), vec2(iw, 22.0));
        let shown = piano_lane::name(v.lane.param);
        let resp = popup_button(ui, &gi, box_r, id("lane_param"), &shown);
        egui::Popup::menu(&resp).show(|ui| {
            piano_lane::menu(ui, &used, &mut v.lane.param);
        });
    }

    let hint = tr("Click: add · Drag: select · Del/Right-click: delete");
    let hint_font = FontId::proportional(10.5);
    let hint_text = crate::mixer::elide(&gi, hint, &hint_font, iw);
    if insp.bottom() - 18.0 > y + 18.0 {
        gi.text(
            pos2(ix, insp.bottom() - 18.0),
            Align2::LEFT_TOP,
            hint_text,
            hint_font,
            Color32::from_gray(0x88),
        );
    }

    // ---- Apply toolbar/inspector actions
    if let Some(command) = act.notes.command {
        note_select::claim_clipboard(ui.ctx(), command);
    }
    edit::apply(p, s, (ti, ri), act.notes, (position, len_beats));
    let v = &mut s.piano;

    // ---- Draw keys, notes, ruler, playhead (after edits so they show immediately)
    let notes = &p.tracks[ti].regions[ri].notes;
    let gk = ui.painter_at(keys);
    gk.rect_filled(keys, 0.0, Color32::from_gray(0x20));
    for pitch in bottom_pitch..=top_pitch {
        let y = y_of(pitch);
        let row = Rect::from_min_size(pos2(keys.left(), y), vec2(KEYS_W, key_h));
        if is_black(pitch) {
            gk.rect_filled(
                Rect::from_min_size(row.min, vec2(KEYS_W * 0.62, key_h)),
                0.0,
                Color32::from_gray(0x14),
            );
            gk.rect_filled(
                Rect::from_min_max(pos2(row.left() + KEYS_W * 0.62, row.top()), row.max),
                0.0,
                Color32::from_gray(0xe2),
            );
        } else {
            gk.rect_filled(row, 0.0, Color32::from_gray(0xee));
            gk.line_segment(
                [row.left_bottom(), row.right_bottom()],
                Stroke::new(1.0, Color32::from_gray(0x9a)),
            );
        }
        if v.held == Some(pitch as u8) {
            gk.rect_filled(
                row,
                0.0,
                Color32::from_rgba_unmultiplied(0x2f, 0x6f, 0xd8, 200),
            );
        }
        if pitch % 12 == 0 {
            gk.text(
                pos2(keys.right() - 4.0, y + key_h / 2.0),
                Align2::RIGHT_CENTER,
                c_label(pitch),
                FontId::proportional(9.5),
                Color32::from_gray(0x30),
            );
        }
    }
    for (i, n) in notes.iter().enumerate() {
        let a = geo.note(n);
        if !geo.shows(&a) {
            continue;
        }
        let r = rect(a);
        let selected = v.selected.contains(&i);
        // Logic draws a note with a light edge of its velocity colour around a deeper body.
        let color = v.extras.color.of(n, info.color).color32();
        let (fill, edge) = if selected {
            (NOTE_SEL, Color32::WHITE)
        } else {
            (
                color.lerp_to_gamma(Color32::from_gray(0x80), 0.3),
                color.lerp_to_gamma(Color32::WHITE, 0.65),
            )
        };
        gg.rect_filled(r, 1.5, fill);
        gg.rect_stroke(r, 1.5, Stroke::new(1.0, edge), StrokeKind::Inside);
    }
    // What the MIDI FX make of the region, outlined over it.
    for &(start, len, pitch) in &fx_notes {
        let r = rect(geo.bar_of(start, len, i32::from(pitch)));
        gg.rect_filled(r, 1.5, Color32::from_white_alpha(18));
        gg.rect_stroke(
            r,
            1.5,
            Stroke::new(1.0, Color32::from_white_alpha(170)),
            StrokeKind::Outside,
        );
    }
    if let Drag::Marquee { from } = &v.drag {
        if let Some(now) = ui.input(|i| i.pointer.hover_pos()) {
            let r = Rect::from_two_pos(Pos2::from(*from), now);
            gg.rect_filled(r, 0.0, Color32::from_white_alpha(22));
            gg.rect_stroke(
                r,
                0.0,
                Stroke::new(1.0, Color32::from_white_alpha(150)),
                StrokeKind::Inside,
            );
        }
    }

    let region = &p.tracks[ti].regions[ri];
    piano_lane::draw(
        &ui.painter_at(Rect::from_min_max(vel_label.min, vel_rect.max)),
        vel_label,
        vel_rect,
        axis,
        v.lane.param,
        &region.notes,
        &region.controls,
        &v.selected,
        &bars,
    );
    let lane = ui.interact(vel_label, id("lane_label"), Sense::click());
    egui::Popup::menu(&lane).show(|ui| {
        let used = piano_lane::used(&region.controls);
        piano_lane::menu(ui, &used, &mut v.lane.param);
    });
    if let Some(pt) = ui.input(|i| i.pointer.hover_pos()) {
        if matches!(v.tool, Tool::Velocity) && grid.contains(pt) {
            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeVertical);
        }
    }
    let notes = &region.notes;
    piano_extras::audition_articulations(&mut s.audition, heard_from, notes, &v.selected);

    // Ruler (absolute bar numbers) and region strip.
    let gr = ui.painter_at(Rect::from_min_max(
        pos2(keys.left(), editor.top()),
        editor.max,
    ));
    gr.rect_filled(
        Rect::from_min_max(
            pos2(keys.left(), editor.top()),
            pos2(editor.right(), grid.top()),
        ),
        0.0,
        Color32::from_gray(0x1f),
    );
    // The part of the ruler over the region is gold, as in Logic.
    let ruler_gold = Color32::from_rgb(
        (region_color.r() as f32 * 0.66) as u8,
        (region_color.g() as f32 * 0.64) as u8,
        (region_color.b() as f32 * 0.64) as u8,
    );
    let gold = Rect::from_min_max(
        pos2(rx0.max(grid.left()), ruler.top()),
        pos2(rx1.min(grid.right()), ruler.bottom()),
    );
    if gold.width() > 0.0 {
        gr.rect_filled(gold, 0.0, ruler_gold);
    }
    for &(rel, bar0) in &bars {
        let x = x_of(rel as f32);
        gr.line_segment(
            [pos2(x, ruler.top() + 3.0), pos2(x, ruler.bottom())],
            Stroke::new(1.0, Color32::from_gray(0x78)),
        );
        if info.labels_bar(bar0, beat_px) {
            gr.text(
                pos2(x + 3.0, ruler.top() + 4.0),
                Align2::LEFT_TOP,
                format!("{}", bar0 + 1),
                FontId::proportional(11.0),
                TEXT,
            );
        }
    }
    let strip = Rect::from_min_max(
        pos2(rx0.max(region_bar.left()), region_bar.top() + 1.0),
        pos2(rx1.min(region_bar.right()), region_bar.bottom()),
    );
    if strip.width() > 0.0 {
        gr.rect_filled(strip, 0.0, region_color);
        gr.rect_stroke(
            strip,
            0.0,
            Stroke::new(1.0, Color32::from_rgb(27, 21, 14)),
            StrokeKind::Inside,
        );
        gr.text(
            pos2(strip.left() + 6.0, strip.center().y),
            Align2::LEFT_CENTER,
            &info.name,
            FontId::proportional(10.5),
            Color32::from_gray(0x20),
        );
    }
    gr.line_segment(
        [
            pos2(keys.left(), grid.top()),
            pos2(editor.right(), grid.top()),
        ],
        Stroke::new(1.0, Color32::from_gray(0x20)),
    );
    let px = x_of(position as f32);
    if px >= grid.left() && px <= grid.right() {
        gg.line_segment(
            [pos2(px, grid.top()), pos2(px, grid.bottom())],
            Stroke::new(1.0, crate::tracks_area::playhead_colors(p.recording).0),
        );
        gr.add(Shape::convex_polygon(
            vec![
                pos2(px - 5.0, ruler.top() + 2.0),
                pos2(px + 5.0, ruler.top() + 2.0),
                pos2(px, ruler.top() + 10.0),
            ],
            crate::tracks_area::playhead_colors(p.recording).1,
            Stroke::NONE,
        ));
    }

    // The Time Handles lie over the region strip, so they are drawn after it.
    if v.extras.show_handles && v.selected.len() > 1 {
        let g = ui.painter_at(region_bar);
        v.dirty |= piano_handles::show(
            ui,
            &g,
            region_bar,
            axis,
            &mut v.handles,
            &mut p.tracks[ti].regions[ri].notes,
            &v.selected,
            step,
            id("handles"),
        );
    }

    // Rebuild the engine song once per gesture, not on every frame of a drag.
    edit::commit(p, v, ui.input(|i| i.pointer.any_down()));
}

#[cfg(test)]
#[path = "piano_roll_tests.rs"]
mod pointer_tests;
