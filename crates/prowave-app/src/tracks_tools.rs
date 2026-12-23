//! The interface of [`prowave_studio::tracks_tools`].
pub(crate) use prowave_studio::tracks_tools::*;

use crate::model::Project;
pub(crate) use crate::tracks_area::tools::{apply, Pending};
use crate::tracks_area::{tools, Span, TrackTool, TracksView};
use crate::tracks_content::content;
use egui::{vec2, Color32, CursorIcon, Key, Pos2, Rect, Stroke, StrokeKind, Ui};

/// Whether `tool` is an automation tool that has just been taken up: the Tracks area then
/// shows the lanes it works on.
pub(crate) fn takes_up_automation(state: &mut State, tool: TrackTool) -> bool {
    let new = state.last != Some(tool);
    state.last = Some(tool);
    new && matches!(
        tool,
        TrackTool::AutomationSelect | TrackTool::AutomationCurve
    )
}

/// The tool to use this frame: the one in hand, or the Command-click tool while Command is held
/// (decided when the button goes down, so letting go of the key does not change a drag).
pub(crate) fn in_hand(ui: &Ui, v: &mut TracksView) -> TrackTool {
    let (command, down, pressed) = ui.input(|i| {
        (
            i.modifiers.command,
            i.pointer.primary_down(),
            i.pointer.primary_pressed(),
        )
    });
    let held = v.tools.command_tool.filter(|_| command);
    if pressed || !down {
        v.tools.swapped = held;
    }
    v.tools.swapped.unwrap_or(v.tool)
}

/// The pointer over a region with `tool`.
fn cursor(tool: TrackTool) -> Option<CursorIcon> {
    Some(match tool {
        TrackTool::Eraser | TrackTool::Scissors | TrackTool::Glue => CursorIcon::Crosshair,
        TrackTool::Text => CursorIcon::Text,
        TrackTool::Mute => CursorIcon::PointingHand,
        TrackTool::Zoom => CursorIcon::ZoomIn,
        TrackTool::Gain => CursorIcon::ResizeVertical,
        TrackTool::Slide | TrackTool::Rotate | TrackTool::Flex => CursorIcon::ResizeHorizontal,
        _ => return None,
    })
}

/// What the region tools need from the Tracks area.
pub(crate) struct Ctx<'a> {
    pub tool: TrackTool,
    pub at: (usize, usize),
    pub resp: &'a egui::Response,
    /// The region's whole rectangle, also where it is out of view.
    pub full: Rect,
    pub beat_of: &'a dyn Fn(f32) -> f64,
    pub snap: &'a dyn Fn(f64) -> f64,
}

/// What the tool in hand does with a region's pointer. `true` when the Tracks area must not
/// treat it as a click or drag of its own.
pub(crate) fn region(
    ui: &Ui,
    p: &mut Project,
    v: &mut TracksView,
    status: &mut Option<String>,
    c: &Ctx,
    pending: &mut Option<Pending>,
    changed: &mut bool,
) -> bool {
    if let Some(icon) = cursor(c.tool) {
        if c.resp.hovered() {
            ui.ctx().set_cursor_icon(icon);
        }
    }
    let click = c.resp.clicked();
    let pointer = c.resp.interact_pointer_pos();
    match c.tool {
        TrackTool::Pointer
        | TrackTool::Pencil
        | TrackTool::Solo
        | TrackTool::Fade
        | TrackTool::Marquee => return false,
        TrackTool::Zoom | TrackTool::AutomationSelect | TrackTool::AutomationCurve => {}
        TrackTool::Eraser | TrackTool::Mute | TrackTool::Glue | TrackTool::Text => {
            if click {
                tools::click(c.tool, p, v, c.at, 0.0, false, pending, changed);
            }
        }
        TrackTool::Scissors => {
            if let (true, Some(pt)) = (click, pointer) {
                let at = (c.snap)((c.beat_of)(pt.x));
                let equal = ui.input(|i| i.modifiers.alt);
                tools::click(c.tool, p, v, c.at, at, equal, pending, changed);
            }
        }
        TrackTool::Gain => gain(ui, p, v, c, changed),
        TrackTool::Slide | TrackTool::Rotate => content(ui, p, v, status, c, changed),
        TrackTool::Flex => {
            // The marker under the pointer is made here; the Tracks area then drags it.
            let pressed = c.resp.drag_started() || click;
            let from = ui.input(|i| i.pointer.press_origin()).or(pointer);
            let flexed = match from {
                Some(pt) if pressed => {
                    let full = Span {
                        left: c.full.left(),
                        width: c.full.width(),
                    };
                    tools::flex_marker(p, c.at, full, pt.x, changed)
                }
                _ => tools::has_flex(p, c.at),
            };
            return !flexed;
        }
    }
    true
}

/// The Gain tool: dragging up or down changes the region gain, 0.1 dB a point.
fn gain(ui: &Ui, p: &mut Project, v: &mut TracksView, c: &Ctx, changed: &mut bool) {
    let origin = ui.input(|i| i.pointer.press_origin());
    if c.resp.drag_started() {
        tools::gain_begin(p, v, c.at, origin.map(|o| o.y));
    }
    let Some(pt) = c.resp.interact_pointer_pos() else {
        return;
    };
    if v.tools.gain.is_none() {
        return;
    }
    if let Some(db) = tools::gain_to(p, v, c.at, pt.y) {
        crate::drag_feedback::drag_feedback(ui.ctx(), c.resp, || format!("{db:+.1} dB"));
    }
    if c.resp.drag_stopped() {
        v.tools.gain = None;
        *changed = true;
    }
}

/// The Text tool's field over the region being renamed. `true` when a name changed.
pub(crate) fn rename_field(
    ui: &Ui,
    p: &mut Project,
    v: &mut TracksView,
    at: (usize, usize),
    full: Rect,
) -> bool {
    let Some((t, r, mut name)) = v.tools.renaming.take_if(|x| (x.0, x.1) == at) else {
        return false;
    };
    let id = egui::Id::unique(("region_rename", t, r));
    let mut done = false;
    let cancelled = ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Escape));
    egui::Area::new(id.with("area"))
        .order(egui::Order::Foreground)
        .fixed_pos(full.left_top() + vec2(2.0, 1.0))
        .show(ui.ctx(), |ui| {
            let field = ui.add(
                egui::TextEdit::singleline(&mut name)
                    .id(id)
                    .char_limit(tools::MOST_NAME)
                    .desired_width((full.width() - 8.0).clamp(80.0, 260.0)),
            );
            done = field.lost_focus();
            if !done {
                field.request_focus();
            }
        });
    if cancelled {
        return false;
    }
    if !done {
        v.tools.renaming = Some((t, r, name));
        return false;
    }
    tools::rename_region(p, (t, r), &name)
}

/// The Zoom tool over the lanes: a drag zooms into its rectangle, a click goes back.
pub(crate) fn zoom(ui: &Ui, v: &mut TracksView, lanes: Rect) {
    let (pressed, down, pos) = ui.input(|i| {
        (
            i.pointer.primary_pressed(),
            i.pointer.primary_down(),
            i.pointer.interact_pos(),
        )
    });
    if pressed {
        v.tools.zoom_from = pos.filter(|p| lanes.contains(*p)).map(Into::into);
    }
    let (Some(from), Some(at)) = (v.tools.zoom_from.map(Pos2::from), pos) else {
        return;
    };
    let at = at.clamp(lanes.min, lanes.max);
    let area = Rect::from_two_pos(from, at);
    let dragged = area.width() > 6.0;
    if down {
        if dragged {
            let g = ui.ctx().layer_painter(egui::LayerId::new(
                egui::Order::Foreground,
                egui::Id::unique("zoom_box"),
            ));
            g.rect_filled(area, 0.0, Color32::from_white_alpha(20));
            g.rect_stroke(
                area,
                0.0,
                Stroke::new(1.0, Color32::WHITE),
                StrokeKind::Inside,
            );
        }
        return;
    }
    v.tools.zoom_from = None;
    if !dragged {
        tools::zoom_back(v);
        return;
    }
    let into = area.min - lanes.min;
    let size = (area.width(), area.height());
    tools::zoom_to(v, (lanes.width(), lanes.height()), (into.x, into.y), size);
}

/// [`tools::zoom_into`] with egui's rectangles, for tests.
#[cfg(test)]
fn zoom_into(v: &mut TracksView, lanes: Rect, area: Rect) {
    let into = area.min - lanes.min;
    let size = (area.width(), area.height());
    tools::zoom_into(v, (lanes.width(), lanes.height()), (into.x, into.y), size);
}

/// The corner of a lanes area, for tests.
#[cfg(test)]
fn lanes_area() -> Rect {
    Rect::from_min_size(egui::pos2(100.0, 100.0), vec2(400.0, 200.0))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::model::TrackKind;

    #[test]
    fn scissors_cut_once_or_into_equal_pieces() {
        let mut p = Project::empty();
        let t = p.add_track(TrackKind::Instrument);
        p.add_midi_region(t, 1.0, 4.0).unwrap();
        let mut v = TracksView::default();
        let mut status = None;
        let pending = Pending::Split {
            at: 4.0,
            targets: vec![(t, 0)],
            equal: true,
        };
        assert!(apply(pending, &mut p, &mut v, &mut status));
        let mut starts: Vec<f32> = p.tracks[t].regions.iter().map(|r| r.start_bar).collect();
        starts.sort_by(f32::total_cmp);
        assert_eq!(starts, [1.0, 2.0, 3.0, 4.0]);
        // Glue puts two of them back together.
        assert!(apply(Pending::Glue(t, 0), &mut p, &mut v, &mut status));
        assert_eq!(p.tracks[t].regions.len(), 3);
        assert_eq!(p.tracks[t].regions[0].len_bars, 2.0);
    }

    #[test]
    fn zooming_into_a_rectangle_scales_and_scrolls_to_it() {
        let mut v = TracksView::default();
        (v.bar_w, v.row_h, v.scroll_x, v.scroll_y) = (100.0, 80.0, 0.0, 0.0);
        let area = Rect::from_min_size(egui::pos2(200.0, 150.0), vec2(100.0, 100.0));
        zoom_into(&mut v, lanes_area(), area);
        assert_eq!((v.bar_w, v.row_h), (400.0, 160.0));
        assert_eq!((v.scroll_x, v.scroll_y), (400.0, 100.0));
    }
}
