//! The Tracks area's tools that act on regions: Eraser, Text, Scissors, Glue, Mute, Zoom, Flex,
//! Gain, Slide and Rotate, as Logic Pro's tool menu names them. Pointer, Pencil, Solo, Fade and
//! Marquee are part of the Tracks area itself; the two automation tools work on the lanes
//! ([`crate::automation_lanes`]).

use egui::{pos2, vec2, Color32, CursorIcon, Key, Pos2, Rect, Stroke, StrokeKind, Ui};

use crate::i18n::tr;
use crate::model::{AudioRegion, Note, Project, Region, MAX_REGION_GAIN, MIN_REGION_GAIN};
use crate::tracks_area::{TrackTool, TracksView};

/// The narrowest and widest a bar can be, and a track can be, when zooming with the Zoom tool.
const BAR_W: (f32, f32) = (6.0, 600.0);
const ROW_H: (f32, f32) = (40.0, 400.0);
/// Zooms that can be stepped back from.
const MOST_ZOOMS: usize = 16;
/// The longest region name the Text tool takes.
const MOST_NAME: usize = 128;
/// The widest a Flex marker is found under the pointer, in points.
const MARKER_REACH: f32 = 6.0;

/// What the tools remember between frames.
#[derive(Default)]
pub struct State {
    /// The tool that works while Command (Ctrl) is held.
    pub command_tool: Option<TrackTool>,
    /// The tool in hand since the button went down, when Command swapped it.
    swapped: Option<TrackTool>,
    /// The region being renamed and its new name so far.
    renaming: Option<(usize, usize, String)>,
    gain: Option<GainDrag>,
    content: Option<ContentDrag>,
    /// The tool of the last frame.
    last: Option<TrackTool>,
    /// Horizontal Auto Zoom: the view keeps fitting the whole song.
    pub auto_zoom: bool,
    /// Waveform Zoom: waveforms are drawn taller.
    pub wave_zoom: bool,
    zoom_from: Option<Pos2>,
    /// The views a Zoom tool drag left: bar width, row height and scroll.
    zoom_back: Vec<[f32; 4]>,
}

struct GainDrag {
    from_y: f32,
    /// (track, region, gain when the drag began).
    items: Vec<(usize, usize, f32)>,
}

struct ContentDrag {
    at: (usize, usize),
    from_beat: f64,
    /// The region as it was.
    was: Box<Region>,
    moved: f64,
}

/// A change that waits until the regions have been drawn, as it adds or removes some.
#[derive(Debug, PartialEq)]
pub(crate) enum Pending {
    Delete,
    Split {
        at: f64,
        targets: Vec<(usize, usize)>,
        equal: bool,
    },
    Glue(usize, usize),
}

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

/// The regions a tool works on: the selection when the clicked region is in it.
fn targets(v: &TracksView, at: (usize, usize)) -> Vec<(usize, usize)> {
    if v.is_selected(at.0, at.1) {
        v.selection()
    } else {
        vec![at]
    }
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
    let (t, r) = c.at;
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
        TrackTool::Eraser => {
            if click {
                if !v.is_selected(t, r) {
                    v.select_only(t, r);
                }
                p.selected_track = t;
                *pending = Some(Pending::Delete);
            }
        }
        TrackTool::Mute => {
            if click {
                let mute = !p.tracks[t].regions[r].params.mute;
                for (t, r) in targets(v, c.at) {
                    if let Some(x) = p.tracks.get_mut(t).and_then(|t| t.regions.get_mut(r)) {
                        x.params.mute = mute;
                    }
                }
                *changed = true;
            }
        }
        TrackTool::Scissors => {
            if let (true, Some(pt)) = (click, pointer) {
                *pending = Some(Pending::Split {
                    at: (c.snap)((c.beat_of)(pt.x)),
                    targets: targets(v, c.at),
                    equal: ui.input(|i| i.modifiers.alt),
                });
            }
        }
        TrackTool::Glue => {
            if click {
                *pending = Some(Pending::Glue(t, r));
            }
        }
        TrackTool::Text => {
            if click {
                v.select_only(t, r);
                v.tools.renaming = Some((t, r, p.tracks[t].regions[r].name.clone()));
            }
        }
        TrackTool::Gain => gain(ui, p, v, c, changed),
        TrackTool::Slide | TrackTool::Rotate => content(ui, p, v, status, c, changed),
        TrackTool::Flex => {
            // The marker under the pointer is made here; the Tracks area then drags it.
            let pressed = c.resp.drag_started() || click;
            let from = ui.input(|i| i.pointer.press_origin()).or(pointer);
            let flexed = match from {
                Some(pt) if pressed => flex_marker(p, c.at, c.full, pt.x, changed),
                _ => p.tracks[t].regions[r]
                    .audio
                    .as_ref()
                    .is_some_and(|a| a.flex.is_some()),
            };
            return !flexed;
        }
    }
    true
}

/// Makes a Flex marker at `x` unless one is there, turning Flex Time on for the region first.
/// `false` when the region has no audio that can be flexed.
fn flex_marker(
    p: &mut Project,
    (t, r): (usize, usize),
    full: Rect,
    x: f32,
    changed: &mut bool,
) -> bool {
    let Some(track) = p.tracks.get_mut(t) else {
        return false;
    };
    // The track's Flex mode (Track Inspector), else Logic's usual choice.
    let mode = track.params.flex_mode.unwrap_or_default();
    let Some(region) = track.regions.get_mut(r) else {
        return false;
    };
    if region.folder.is_some() {
        return false;
    }
    let Some(a) = region.audio.as_mut() else {
        return false;
    };
    if a.flex.is_none() {
        a.flex = Some(crate::flex_edit::FlexEdit::new(a.file.clone(), mode));
        *changed = true;
    }
    let (from, secs) = crate::flex_edit::shown_span(a);
    let Some(f) = a.flex.as_mut() else {
        return false;
    };
    let per_sec = f64::from(full.width()) / secs;
    if per_sec <= 0.0 {
        return false;
    }
    let dst = from + (f64::from(x - full.left()) / per_sec).clamp(0.0, secs);
    let reach = f64::from(MARKER_REACH) / per_sec;
    if crate::flex_edit::marker_near(&f.markers, dst, reach).is_none() {
        let src = crate::flex_edit::source_at(&f.markers, dst);
        if crate::flex_edit::add_marker(&mut f.markers, src, dst).is_some() {
            *changed = true;
        }
    }
    true
}

/// The Gain tool: dragging up or down changes the region gain, 0.1 dB a point.
fn gain(ui: &Ui, p: &mut Project, v: &mut TracksView, c: &Ctx, changed: &mut bool) {
    let origin = ui.input(|i| i.pointer.press_origin());
    if c.resp.drag_started() {
        let items: Vec<_> = targets(v, c.at)
            .into_iter()
            .filter_map(|(t, r)| {
                let x = p.tracks.get(t)?.regions.get(r)?;
                x.audio.as_ref().map(|_| (t, r, x.params.gain_db))
            })
            .collect();
        v.tools.gain = origin.map(|o| GainDrag { from_y: o.y, items });
    }
    let (Some(drag), Some(pt)) = (v.tools.gain.as_ref(), c.resp.interact_pointer_pos()) else {
        return;
    };
    let by = ((drag.from_y - pt.y).round()) * 0.1;
    let mut shown = None;
    for &(t, r, was) in &drag.items {
        let Some(x) = p.tracks.get_mut(t).and_then(|t| t.regions.get_mut(r)) else {
            continue;
        };
        x.params.gain_db = (was + by).clamp(MIN_REGION_GAIN, MAX_REGION_GAIN);
        if (t, r) == c.at {
            shown = Some(x.params.gain_db);
        }
    }
    if let Some(db) = shown {
        crate::drag_feedback::drag_feedback(ui.ctx(), c.resp, || format!("{db:+.1} dB"));
    }
    if c.resp.drag_stopped() {
        v.tools.gain = None;
        *changed = true;
    }
}

/// The Slide and Rotate tools: dragging moves what is in the region while its edges stay put.
/// Slide shows other parts of the recording; Rotate brings what leaves one end in at the other.
fn content(
    ui: &Ui,
    p: &mut Project,
    v: &mut TracksView,
    status: &mut Option<String>,
    c: &Ctx,
    changed: &mut bool,
) {
    let (t, r) = c.at;
    if c.resp.drag_started() {
        let region = &p.tracks[t].regions[r];
        let refused = if region.folder.is_some() {
            Some(tr("Flatten the take folder first"))
        } else if region.generated.is_some() {
            Some(tr("Convert the region to MIDI first"))
        } else if region.audio.as_ref().is_some_and(|a| a.flex.is_some()) {
            Some(tr("Remove the region's Flex edits first"))
        } else {
            None
        };
        if let Some(message) = refused {
            *status = Some(message.into());
            return;
        }
        if let Some(o) = ui.input(|i| i.pointer.press_origin()) {
            v.tools.content = Some(ContentDrag {
                at: c.at,
                from_beat: (c.beat_of)(o.x),
                was: Box::new(region.clone()),
                moved: 0.0,
            });
        }
    }
    let Some(mut drag) = v.tools.content.take().filter(|d| d.at == c.at) else {
        return;
    };
    if let Some(pt) = c.resp.interact_pointer_pos() {
        drag.moved = (c.snap)((c.beat_of)(pt.x)) - (c.snap)(drag.from_beat);
    }
    let rotate = c.tool == TrackTool::Rotate;
    let len = p.region_len_beats(&drag.was);
    let secs = {
        let map = p.tempo_map();
        let start = p.region_start_beats(&drag.was);
        map.seconds_at(start + drag.moved) - map.seconds_at(start)
    };
    if drag.was.audio.is_none() {
        let (notes, controls) = if rotate {
            rotated(&drag.was, drag.moved as f32, len as f32)
        } else {
            slid(&drag.was, drag.moved as f32, len as f32)
        };
        let region = &mut p.tracks[t].regions[r];
        region.notes = notes;
        region.controls = controls;
    } else if !rotate {
        if let Some(a) = &drag.was.audio {
            let by = (secs * f64::from(a.file.sample_rate)).round() as i64;
            let by = if drag.was.params.reverse { -by } else { by };
            p.tracks[t].regions[r].audio = Some(slid_audio(a, by));
        }
    }
    let shown = drag.moved;
    crate::drag_feedback::drag_feedback(ui.ctx(), c.resp, || format!("{shown:+.3}"));
    if c.resp.drag_stopped() {
        if let (true, Some(a)) = (rotate, &drag.was.audio) {
            let by = (secs * f64::from(a.file.sample_rate)).round() as i64;
            let by = if drag.was.params.reverse { -by } else { by };
            if by != 0 {
                match rotated_audio(a, by, &drag.was.name, &crate::project_io::recordings_dir()) {
                    Ok(audio) => p.tracks[t].regions[r].audio = Some(audio),
                    Err(e) => *status = Some(e),
                }
            }
        } else if drag.was.audio.as_ref() == p.tracks[t].regions[r].audio.as_ref()
            && drag.was.audio.is_some()
            && drag.moved != 0.0
        {
            *status = Some(tr("The region has nothing of its recording left to slide to").into());
        }
        *changed = true;
    } else {
        v.tools.content = Some(drag);
    }
}

/// The notes and controllers of `was` moved `by` beats; what leaves the region is dropped.
fn slid(was: &Region, by: f32, len: f32) -> (Vec<Note>, Vec<crate::model::Control>) {
    let inside = |start: f32| start >= 0.0 && start < len;
    let notes = was
        .notes
        .iter()
        .filter(|n| inside(n.start + by))
        .map(|n| Note {
            start: n.start + by,
            len: n.len.min(len - (n.start + by)),
            ..*n
        })
        .collect();
    let controls = was
        .controls
        .iter()
        .filter(|c| inside(c.start + by))
        .map(|c| crate::model::Control {
            start: c.start + by,
            ..*c
        })
        .collect();
    (notes, controls)
}

/// The notes and controllers of `was` turned round by `by` beats within the region.
fn rotated(was: &Region, by: f32, len: f32) -> (Vec<Note>, Vec<crate::model::Control>) {
    if len <= 0.0 {
        return (was.notes.clone(), was.controls.clone());
    }
    let turned = |start: f32| (start + by).rem_euclid(len);
    let mut notes: Vec<Note> = was
        .notes
        .iter()
        .map(|n| {
            let start = turned(n.start);
            Note {
                start,
                len: n.len.min(len - start),
                ..*n
            }
        })
        .collect();
    notes.sort_by(|a, b| a.start.total_cmp(&b.start));
    let mut controls: Vec<_> = was
        .controls
        .iter()
        .map(|c| crate::model::Control {
            start: turned(c.start),
            ..*c
        })
        .collect();
    controls.sort_by(|a, b| a.start.total_cmp(&b.start));
    (notes, controls)
}

/// `a` playing the part of its recording `by` frames earlier (its sound moves later), as far as
/// the recording goes.
fn slid_audio(a: &AudioRegion, by: i64) -> AudioRegion {
    let (start, len) = a.part();
    let last = a.file.frames.saturating_sub(len);
    let start = (start as i64 - by).clamp(0, last as i64) as u64;
    if (start, len) == a.part() {
        return a.clone();
    }
    AudioRegion {
        start_frame: start,
        len_frames: Some(len),
        ..a.clone()
    }
}

/// The region's part of its recording turned round by `by` frames, written to a new file in
/// `dir`. The recording itself is not changed.
fn rotated_audio(
    a: &AudioRegion,
    by: i64,
    name: &str,
    dir: &std::path::Path,
) -> Result<AudioRegion, String> {
    let (start, len) = a.part();
    let all = a
        .file
        .read_stereo_up_to(crate::audio_takes::MAX_SECONDS, |_, _| true)
        .map_err(|e| e.to_string())?
        .unwrap_or_default();
    let from = (start as usize * 2).min(all.len());
    let to = ((start + len) as usize * 2).min(all.len());
    let mut part = all[from..to].to_vec();
    if part.len() >= 2 {
        let frames = (part.len() / 2) as i64;
        part.rotate_right(by.rem_euclid(frames) as usize * 2);
    }
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let stem: String = name
        .chars()
        .filter(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_'))
        .take(40)
        .collect();
    let file =
        crate::audio_takes::write(dir, &format!("{stem} rotated"), &part, a.file.sample_rate)?;
    Ok(crate::audio_takes::region_of(file))
}

/// Does what a tool left for after the regions were drawn. `true` when the song changed.
pub(crate) fn apply(
    pending: Pending,
    p: &mut Project,
    v: &mut TracksView,
    status: &mut Option<String>,
) -> bool {
    match pending {
        Pending::Delete => {
            crate::tracks_area::delete_selected(p, v);
            true
        }
        Pending::Split { at, targets, equal } => split(p, v, status, at, targets, equal),
        Pending::Glue(t, r) => glue(p, v, status, t, r),
    }
}

/// Cuts the regions at beat `at`; with `equal`, again every time the same length further on.
fn split(
    p: &mut Project,
    v: &mut TracksView,
    status: &mut Option<String>,
    at: f64,
    mut targets: Vec<(usize, usize)>,
    equal: bool,
) -> bool {
    targets.retain(|&(t, r)| crate::region_edit::can_split_at_beat(p, t, r, at));
    if targets.is_empty() {
        *status = Some(tr("The region cannot be cut there").into());
        return false;
    }
    for (t, r) in targets {
        let piece = at - p.region_start_beats(&p.tracks[t].regions[r]);
        let (mut cut, mut at) = (r, at);
        while crate::region_edit::can_split_at_beat(p, t, cut, at) {
            let Some(right) = crate::region_edit::split_region(p, t, cut, at) else {
                break;
            };
            if !equal {
                break;
            }
            (cut, at) = (right, at + piece);
        }
    }
    v.clear_selection();
    true
}

/// Joins the selected regions when the clicked one is among several selected, else it and the
/// region after it on its track.
fn glue(
    p: &mut Project,
    v: &mut TracksView,
    status: &mut Option<String>,
    t: usize,
    r: usize,
) -> bool {
    if !v.is_selected(t, r) || v.selection().len() < 2 {
        let start = p.region_start_beats(&p.tracks[t].regions[r]);
        let next = p.tracks[t]
            .regions
            .iter()
            .enumerate()
            .filter(|&(i, x)| i != r && p.region_start_beats(x) > start)
            .min_by(|a, b| {
                p.region_start_beats(a.1)
                    .total_cmp(&p.region_start_beats(b.1))
            })
            .map(|(i, _)| i);
        let Some(next) = next else {
            *status = Some(tr("There is no region after it to glue to").into());
            return false;
        };
        v.select_many(&[(t, r), (t, next)]);
    }
    if !crate::region_edit::can_join(p, v) {
        *status = Some(tr("These regions cannot be joined").into());
        return false;
    }
    crate::region_edit::join_selected(p, v);
    true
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
                    .char_limit(MOST_NAME)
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
    // A leading `*` marks a region being recorded.
    let name = name.trim().trim_start_matches('*').trim();
    match p.tracks.get_mut(t).and_then(|t| t.regions.get_mut(r)) {
        Some(region) if !name.is_empty() && region.name != name => {
            region.name = name.to_string();
            true
        }
        _ => false,
    }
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
        v.tools.zoom_from = pos.filter(|p| lanes.contains(*p));
    }
    let (Some(from), Some(at)) = (v.tools.zoom_from, pos) else {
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
        if let Some([bar_w, row_h, x, y]) = v.tools.zoom_back.pop() {
            (v.bar_w, v.row_h, v.scroll_x, v.scroll_y) = (bar_w, row_h, x, y);
        }
        return;
    }
    if v.tools.zoom_back.len() >= MOST_ZOOMS {
        v.tools.zoom_back.remove(0);
    }
    v.tools
        .zoom_back
        .push([v.bar_w, v.row_h, v.scroll_x, v.scroll_y]);
    zoom_into(v, lanes, area);
}

/// Scrolls and scales so that `area` of the lanes fills them.
fn zoom_into(v: &mut TracksView, lanes: Rect, area: Rect) {
    let into = area.min - lanes.min;
    let wide = (v.bar_w * lanes.width() / area.width().max(1.0)).clamp(BAR_W.0, BAR_W.1);
    v.scroll_x = (v.scroll_x + into.x) * wide / v.bar_w;
    v.bar_w = wide;
    // A drag along one row keeps the track height.
    if area.height() > 12.0 {
        let high = (v.row_h * lanes.height() / area.height()).clamp(ROW_H.0, ROW_H.1);
        v.scroll_y = (v.scroll_y + into.y) * high / v.row_h;
        v.row_h = high;
    }
}

/// The corner of a lanes area, for tests.
#[cfg(test)]
fn lanes_area() -> Rect {
    Rect::from_min_size(pos2(100.0, 100.0), vec2(400.0, 200.0))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::model::{Control, TrackKind};

    fn note(start: f32, len: f32) -> Note {
        Note {
            start,
            len,
            pitch: 60,
            vel: 90,
        }
    }

    fn midi_region() -> Region {
        let mut p = Project::empty();
        let t = p.add_track(TrackKind::Instrument);
        let r = p.add_midi_region(t, 1.0, 1.0).unwrap();
        let mut region = p.tracks[t].regions[r].clone();
        region.notes = vec![note(0.0, 1.0), note(3.0, 1.0)];
        region.controls = vec![Control {
            start: 2.0,
            num: 64,
            val: 127,
        }];
        region
    }

    #[test]
    fn slide_drops_what_leaves_the_region_and_rotate_brings_it_round() {
        let region = midi_region();
        let (notes, controls) = slid(&region, 1.5, 4.0);
        assert_eq!(notes, vec![note(1.5, 1.0)]);
        assert_eq!(controls[0].start, 3.5);
        let (notes, controls) = rotated(&region, 1.5, 4.0);
        assert_eq!(notes, vec![note(0.5, 1.0), note(1.5, 1.0)]);
        assert_eq!(controls[0].start, 3.5);
        let (notes, _) = rotated(&region, -0.5, 4.0);
        assert_eq!(notes, vec![note(2.5, 1.0), note(3.5, 0.5)]);
    }

    fn audio(dir: &std::path::Path) -> AudioRegion {
        let path = dir.join("ramp.wav");
        let ramp: Vec<f32> = (0..1000).flat_map(|i| [i as f32 / 1000.0; 2]).collect();
        prowave_engine::write_wav(&path, &ramp, 48_000).unwrap();
        crate::audio_takes::region_of(prowave_engine::AudioFile::open(&path).unwrap())
    }

    #[test]
    fn sliding_audio_shows_another_part_and_stops_at_the_ends() {
        let dir = tempfile::tempdir().unwrap();
        let mut a = audio(dir.path());
        (a.start_frame, a.len_frames) = (300, Some(400));
        assert_eq!(slid_audio(&a, 100).part(), (200, 400));
        assert_eq!(slid_audio(&a, -100).part(), (400, 400));
        assert_eq!(slid_audio(&a, 900).part(), (0, 400));
        assert_eq!(slid_audio(&a, -900).part(), (600, 400));
        (a.start_frame, a.len_frames) = (0, None);
        assert_eq!(slid_audio(&a, 50).len_frames, None, "nothing to slide to");
    }

    #[test]
    fn rotating_audio_writes_the_turned_part_and_leaves_the_recording() {
        let dir = tempfile::tempdir().unwrap();
        let mut a = audio(dir.path());
        (a.start_frame, a.len_frames) = (100, Some(400));
        let turned = rotated_audio(&a, 100, "Vox", &dir.path().join("made")).unwrap();
        assert_eq!(turned.part(), (0, 400));
        let samples = turned.file.read_stereo().unwrap();
        // The last 100 frames of the part now come first.
        assert!((samples[0] - 0.4).abs() < 1e-3, "{}", samples[0]);
        assert!((samples[200] - 0.1).abs() < 1e-3, "{}", samples[200]);
        assert_eq!(a.file.read_stereo().unwrap().len(), 2000);
    }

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
        let area = Rect::from_min_size(pos2(200.0, 150.0), vec2(100.0, 100.0));
        zoom_into(&mut v, lanes_area(), area);
        assert_eq!((v.bar_w, v.row_h), (400.0, 160.0));
        assert_eq!((v.scroll_x, v.scroll_y), (400.0, 100.0));
    }
}
