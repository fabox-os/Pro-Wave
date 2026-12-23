//! The Arrangement track (Logic Pro: Global Tracks > Arrangement), shown above the tracks with
//! Track > Show Arrangement Track: the sections of the song.
//!
//! - **+** in its header adds a section of eight bars after the last one; a double-click on an
//!   empty spot adds one there. Double-click a section to rename it, or right-click it for the
//!   usual names, its colour and the rest.
//! - Drag a section to move it with everything in it: onto the middle of another section they
//!   change places, elsewhere it is inserted there. Option-drag copies it. Drag its right edge
//!   to change its length.
//! - Delete empties the selected section of its regions; Delete again removes the section and
//!   closes the gap.
use crate::arrangement::{self as arr, Section, MAX_BAR};
use crate::chord_track::take_delete;
use crate::egui_edge::ToColor32;
use crate::i18n::tr;
use crate::menu_features::{Feature, WindowId};
use crate::model::{Project, MARKER_COLORS};
use crate::rgb::Rgb;
use crate::widgets::context_menu;
use crate::UiState;
use egui::{pos2, vec2, Align2, Color32, FontId, Rect, Sense, Stroke, Ui};

/// Height of the Arrangement track, in points.
pub const HEIGHT: f32 = 24.0;
/// The width of the handle at a section's right edge.
const EDGE: f32 = 6.0;

const BG: Color32 = Color32::from_rgb(0x26, 0x26, 0x26);
const HEADER_BG: Color32 = Color32::from_rgb(0x3a, 0x3a, 0x3a);

#[derive(Clone, Copy)]
struct Drag {
    section: usize,
    /// The right edge is held.
    resize: bool,
    /// Where in the section it was grabbed, in bars.
    grab: f64,
}

#[derive(Default)]
pub struct ArrangementTrack {
    pub shown: bool,
    pub(crate) selected: Option<usize>,
    /// The section being renamed, and what is typed.
    pub(crate) renaming: Option<(usize, String)>,
    drag: Option<Drag>,
}

/// The entries run here.
const LABELS: &[&str] = &["Show Arrangement Track"];

pub(crate) const FEATURE: Feature = Feature {
    labels: LABELS,
    checkable: LABELS,
    checked: |_, _, s| s.arrangement.shown,
    apply: |_, _, s| s.arrangement.shown = !s.arrangement.shown,
    window: Some(WindowId::ArrangementRename),
    ..Feature::NONE
};

/// What letting go of a dragged section does.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Drop {
    /// Insert it before what is at this bar now.
    Move(u32),
    /// Insert a copy before what is at this bar now.
    Copy(u32),
    Swap(usize),
}

/// What dropping section `i`, grabbed `grab` bars into it, does with the pointer at bar `at`.
fn drop_at(sections: &[Section], i: usize, at: f64, grab: f64, copy: bool) -> Option<Drop> {
    let own = sections.get(i)?;
    let over = sections
        .iter()
        .position(|s| f64::from(s.start_bar) <= at && at < f64::from(s.end_bar()));
    if over == Some(i) {
        return None;
    }
    if let Some(j) = over {
        let s = &sections[j];
        let part = (at - f64::from(s.start_bar)) / f64::from(s.len_bars);
        return Some(match (copy, part) {
            (true, p) if p < 0.5 => Drop::Copy(s.start_bar),
            (true, _) => Drop::Copy(s.end_bar()),
            (false, p) if p < 0.25 => Drop::Move(s.start_bar),
            (false, p) if p > 0.75 => Drop::Move(s.end_bar()),
            (false, _) => Drop::Swap(j),
        });
    }
    // In free space: it starts where its outline is.
    let start = (at - grab).round().clamp(0.0, f64::from(MAX_BAR - 1)) as u32;
    if start == own.start_bar {
        return None;
    }
    // A start inside a section means before that section.
    let clear = |bar: u32| {
        sections
            .iter()
            .find(|s| s.start_bar < bar && bar < s.end_bar())
            .map_or(bar, |s| s.start_bar)
    };
    Some(if copy {
        Drop::Copy(clear(start))
    } else if start > own.start_bar {
        // Its own bars go from before it, so it lands on `start`.
        Drop::Move(start + own.len_bars)
    } else {
        Drop::Move(clear(start))
    })
}

fn apply_drop(p: &mut Project, i: usize, drop: Drop) -> Option<usize> {
    let name = p.arrangement.get(i)?.name.clone();
    let color = p.arrangement[i].color;
    let to = match drop {
        Drop::Move(to) => {
            let s = &p.arrangement[i];
            let lands = if to > s.start_bar {
                to.saturating_sub(s.len_bars)
            } else {
                to
            };
            arr::move_section(p, i, to).then_some(lands)
        }
        Drop::Copy(to) => arr::copy_section(p, i, to).then_some(to),
        Drop::Swap(j) => {
            let to = p.arrangement.get(j)?.start_bar;
            let (from, len) = (p.arrangement[i].start_bar, p.arrangement[j].len_bars);
            // Moving right, the two lengths change which bar it lands on.
            let lands = if to > from {
                (to + len).saturating_sub(p.arrangement[i].len_bars)
            } else {
                to
            };
            arr::swap_sections(p, i, j).then_some(lands)
        }
    }?;
    p.arrangement
        .iter()
        .position(|s| s.start_bar == to && s.name == name && s.color == color)
}

/// The names offered for a section.
fn names() -> [&'static str; 7] {
    [
        tr("Intro"),
        tr("Verse"),
        tr("Pre-Chorus"),
        tr("Chorus"),
        tr("Bridge"),
        tr("Solo"),
        tr("Outro"),
    ]
}

/// The name of the next new section: an intro, then verses and choruses in turn.
fn next_name(p: &Project) -> &'static str {
    match p.arrangement.last() {
        None => tr("Intro"),
        Some(s) if s.name == tr("Verse") => tr("Chorus"),
        Some(_) => tr("Verse"),
    }
}

enum Action {
    Rename(usize),
    Name(usize, &'static str),
    Color(usize, Rgb),
    Duplicate(usize),
    Clear(usize),
    Delete(usize),
}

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
    if st.selected.is_some_and(|i| i >= p.arrangement.len()) {
        st.selected = None;
    }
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
            let name = next_name(p);
            st.selected = p.add_section(None, name);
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
            let name = next_name(p);
            let bar = bar_of(pt.x).floor().max(0.0) as u32;
            st.selected = p.add_section(Some(bar), name);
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
        let on_edge = |x: f32| x >= x1 - EDGE.min((x1 - x0) / 3.0);
        if resp.hover_pos().is_some_and(|pt| on_edge(pt.x)) {
            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
        }
        if resp.clicked() || resp.drag_started() {
            st.selected = Some(i);
        }
        if resp.double_clicked() {
            action = Some(Action::Rename(i));
        }
        if resp.drag_started() {
            st.renaming = None;
            if let Some(pt) = ui
                .input(|i| i.pointer.press_origin())
                .or(resp.interact_pointer_pos())
            {
                st.drag = Some(Drag {
                    section: i,
                    resize: on_edge(pt.x),
                    grab: bar_of(pt.x) - f64::from(sec.start_bar),
                });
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
        if let (Some(pt), Some(sec)) = (pos, p.arrangement.get(d.section).cloned()) {
            if d.resize {
                let end = bar_of(pt.x).round().max(0.0) as u32;
                p.resize_section(d.section, end.saturating_sub(sec.start_bar));
            } else {
                let drop = drop_at(&p.arrangement, d.section, bar_of(pt.x), d.grab, copy);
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
                if !down {
                    if let Some(drop) = drop {
                        st.selected = apply_drop(p, d.section, drop);
                    }
                }
            }
        }
        if !down {
            st.drag = None;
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
    if let Some(i) = st.selected {
        if !ui.ctx().egui_wants_keyboard_input() && take_delete(ui) {
            action = Some(if arr::has_regions(p, i) {
                Action::Clear(i)
            } else {
                Action::Delete(i)
            });
        }
    }

    match action {
        Some(Action::Rename(i)) => {
            st.selected = Some(i);
            st.renaming = p.arrangement.get(i).map(|s| (i, s.name.clone()));
        }
        Some(Action::Name(i, name)) => {
            if let Some(s) = p.arrangement.get_mut(i) {
                s.name = name.to_string();
            }
        }
        Some(Action::Color(i, color)) => {
            if let Some(s) = p.arrangement.get_mut(i) {
                s.color = color;
            }
        }
        Some(Action::Duplicate(i)) => {
            if let Some(end) = p.arrangement.get(i).map(Section::end_bar) {
                st.selected = apply_drop(p, i, Drop::Copy(end));
            }
        }
        Some(Action::Clear(i)) => {
            arr::clear_section(p, i);
            s.tracks.clear_selection();
        }
        Some(Action::Delete(i)) => {
            arr::delete_section(p, i);
            st.selected = None;
            s.tracks.clear_selection();
        }
        None => {}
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
    if done == Some(true) && !text.trim().is_empty() {
        p.arrangement[i].name = text.trim().to_string();
    }
    if done.is_some() || !open {
        st.renaming = None;
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests;
