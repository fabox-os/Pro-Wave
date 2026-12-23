//! The Audio Track Editor's waveform: a bar ruler, the trim edges, transient markers and Flex
//! markers. Times here are seconds into the file the region plays (the made sound of a Flex
//! edit).
use crate::audio_editor::View;
use crate::egui_edge::ContextWaker;
use crate::flex_edit::{self, FlexEdit};
use crate::i18n::tr;
use crate::model::Project;
use crate::waker::Waker;
use crate::UiState;
use egui::{pos2, vec2, Color32, FontId, Pos2, Rect, Sense, Stroke, Ui};
use prowave_engine::WarpPoint;

const RULER_H: f32 = 16.0;
/// How near the pointer has to be to take hold of an edge or a marker, in points.
const GRAB: f32 = 5.0;
/// The shortest region a trim leaves, in seconds.
const MIN_LENGTH: f64 = 0.02;

/// What is being dragged.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Drag {
    TrimStart,
    TrimEnd,
    Marker(usize),
    Transient(usize),
    Anchor,
    /// A new selection, from where the drag started.
    Select,
}

/// Makes region `(t, r)` play its file from `from` to `to` seconds (kept inside the file),
/// the sound staying where it is in the song.
pub fn trim(p: &mut Project, (t, r): (usize, usize), from: f64, to: f64) {
    let Some(a) = flex_edit::audio_of(p, t, r) else {
        return;
    };
    let sr = f64::from(a.file.sample_rate.max(1));
    let frames = a.file.frames;
    let total = frames as f64 / sr;
    let (start, len) = a.part();
    let (old_from, old_to) = (start as f64 / sr, (start + len) as f64 / sr);
    if from.is_nan() || to.is_nan() || total <= MIN_LENGTH {
        return;
    }
    let origin = flex_edit::file_origin(p, t, r);
    let map = p.tempo_map();
    let origin_secs = map.seconds_at(origin);
    // Never before the start of the song.
    let lowest = (-origin_secs).max(0.0);
    let from = from.clamp(lowest, (total - MIN_LENGTH).max(lowest));
    let to = to.min(total).max(from + MIN_LENGTH);
    if (from - old_from).abs() < 0.5 / sr && (to - old_to).abs() < 0.5 / sr {
        return;
    }
    let start_bar = p.beats_to_bar(map.beat_at(origin_secs + from).max(0.0));
    let end_bar = p.beats_to_bar(map.beat_at(origin_secs + to).max(0.0));
    let start_frame = ((from * sr).round() as u64).min(frames);
    let end_frame = ((to * sr).round() as u64).clamp(start_frame, frames);
    let region = &mut p.tracks[t].regions[r];
    region.start_bar = start_bar as f32 + 1.0;
    region.len_bars = ((end_bar - start_bar) as f32).max(1.0 / 64.0);
    if let Some(a) = region.audio.as_mut() {
        a.start_frame = start_frame;
        a.len_frames = (end_frame < frames).then_some(end_frame - start_frame);
    }
    p.song_rev += 1;
}

/// The transients of the region as they play (seconds into its file), and as moments of the
/// recording.
pub(crate) fn transients(
    s: &mut UiState,
    waker: &Waker,
    p: &Project,
    (t, r): (usize, usize),
) -> Vec<(f64, f64)> {
    let Some(a) = flex_edit::audio_of(p, t, r) else {
        return Vec::new();
    };
    let edit = a.flex.as_ref();
    let source = match edit.and_then(|f| f.transients.clone()) {
        Some(edited) => edited,
        None => {
            let sensitivity = edit.map_or(0.5, |f| f.sensitivity);
            let path = flex_edit::recording_path(a);
            match s.audio_editor.strength(waker, path) {
                Some(strength) => prowave_engine::transients(strength, sensitivity),
                None => return Vec::new(),
            }
        }
    };
    source
        .into_iter()
        .map(|src| (src, edit.map_or(src, |f| f.place_of(src))))
        .collect()
}

/// The region's Flex edit, made (neutral) when it has none.
fn edit_of(p: &mut Project, (t, r): (usize, usize)) -> Option<&mut FlexEdit> {
    let mode = flex_edit::audio_of(p, t, r)?
        .flex
        .as_ref()
        .map(|f| f.mode)
        .unwrap_or_default();
    flex_edit::set_mode(p, t, r, mode);
    p.tracks[t].regions[r].audio.as_mut()?.flex.as_mut()
}

/// Changes the recording's transients (`change` gets them in source seconds, in order).
pub(crate) fn edit_transients(
    p: &mut Project,
    at: (usize, usize),
    list: &[(f64, f64)],
    change: impl FnOnce(&mut Vec<f64>),
) {
    let Some(f) = edit_of(p, at) else { return };
    let mut times: Vec<f64> = list.iter().map(|x| x.0).collect();
    change(&mut times);
    times.retain(|x| x.is_finite() && *x >= 0.0);
    times.sort_by(f64::total_cmp);
    times.dedup_by(|a, b| (*a - *b).abs() < 0.002);
    f.transients = Some(times);
    p.song_rev += 1;
}

/// Puts a Flex marker on the moment playing at `dst`. With `anchors`, the transients before
/// and after are pinned where they play, so only the sound between them stretches (Logic:
/// clicking in the lower half of the waveform). A click near a transient takes it.
pub(crate) fn add_marker(
    p: &mut Project,
    at: (usize, usize),
    dst: f64,
    near: f64,
    list: &[(f64, f64)],
    anchors: bool,
) -> Option<usize> {
    let f = edit_of(p, at)?;
    let snapped = list
        .iter()
        .map(|x| x.1)
        .filter(|x| (x - dst).abs() <= near)
        .min_by(|a, b| (a - dst).abs().total_cmp(&(b - dst).abs()));
    let dst = snapped.unwrap_or(dst);
    let src = flex_edit::source_at(&f.markers, dst);
    let src_of = |d: f64| flex_edit::source_at(&f.markers, d);
    let mut pins = Vec::new();
    if anchors {
        let mut before = list.iter().map(|x| x.1).filter(|x| *x < dst - 0.01);
        let after = list.iter().map(|x| x.1).filter(|x| *x > dst + 0.01);
        pins.extend(before.next_back().map(|d| (src_of(d), d)));
        pins.extend(after.take(1).map(|d| (src_of(d), d)));
    }
    for (src, dst) in pins {
        flex_edit::add_marker(&mut f.markers, src, dst);
    }
    flex_edit::add_marker(&mut f.markers, src, dst);
    let found = flex_edit::marker_near(&f.markers, dst, 0.003);
    p.song_rev += 1;
    found
}

/// Where things are on screen.
struct Scale {
    rect: Rect,
    /// Points per second.
    pps: f64,
}

impl Scale {
    fn x(&self, secs: f64) -> f32 {
        self.rect.left() + (secs * self.pps) as f32
    }

    fn secs(&self, x: f32) -> f64 {
        f64::from(x - self.rect.left()) / self.pps.max(1e-9)
    }
}

pub(crate) fn canvas(ui: &mut Ui, p: &mut Project, s: &mut UiState, t: usize, r: usize) {
    let Some(a) = flex_edit::audio_of(p, t, r) else {
        return;
    };
    let total = a.file.duration_secs().max(MIN_LENGTH);
    let visible = ui.available_width().max(50.0);
    let height = ui.available_height().clamp(90.0, 360.0);
    let pps = if s.audio_editor.zoom > 0.0 {
        f64::from(s.audio_editor.zoom).max(f64::from(visible) / total)
    } else {
        f64::from(visible) / total
    };
    // A very long file at a high zoom would make a huge widget.
    let width = ((total * pps) as f32).min(200_000.0);
    let pps = f64::from(width) / total;
    let flex_view = s.audio_editor.view == View::FlexTime;
    let editing_transients = s.audio_editor.edit_transients;
    let list = if flex_view || editing_transients {
        transients(s, &ui.ctx().waker(), p, (t, r))
    } else {
        Vec::new()
    };
    egui::ScrollArea::horizontal()
        .auto_shrink(false)
        .show(ui, |ui| {
            let (rect, resp) = ui.allocate_exact_size(vec2(width, height), Sense::click_and_drag());
            let view = Scale { rect, pps };
            paint(ui, p, (t, r), &view, &list, flex_view);
            paint_marks(ui, p, s, (t, r), &view);
            interact(ui, p, s, (t, r), &view, &list, &resp);
        });
}

fn paint(
    ui: &Ui,
    p: &Project,
    (t, r): (usize, usize),
    view: &Scale,
    list: &[(f64, f64)],
    flex_view: bool,
) {
    let Some(a) = flex_edit::audio_of(p, t, r) else {
        return;
    };
    let rect = view.rect;
    let g = ui.painter_at(rect.intersect(ui.clip_rect()));
    g.rect_filled(rect, 2.0, Color32::from_gray(0x1e));
    let wave = Rect::from_min_max(pos2(rect.left(), rect.top() + RULER_H), rect.max);

    // The ruler: bars (and beats when there is room) of the song under the file.
    let map = p.tempo_map();
    let origin = map.seconds_at(flex_edit::file_origin(p, t, r));
    let total = a.file.duration_secs();
    let first = p.beats_to_bar(map.beat_at(origin).max(0.0)).floor() as u32;
    for bar in first..first.saturating_add(4096) {
        let beat = p.bar_to_beats(f64::from(bar));
        let secs = map.seconds_at(beat) - origin;
        if secs > total {
            break;
        }
        let x = view.x(secs);
        g.line_segment(
            [pos2(x, rect.top()), pos2(x, rect.bottom())],
            Stroke::new(1.0, Color32::from_white_alpha(40)),
        );
        g.text(
            pos2(x + 3.0, rect.top() + RULER_H / 2.0),
            egui::Align2::LEFT_CENTER,
            (bar + 1).to_string(),
            FontId::proportional(10.0),
            Color32::from_gray(0xa0),
        );
        let beats = p.bar_len(bar).ceil() as u32;
        for k in 1..beats {
            let x = view.x(map.seconds_at(beat + f64::from(k)) - origin);
            if (x - view.x(secs)) / k as f32 > 12.0 {
                g.line_segment(
                    [pos2(x, wave.top()), pos2(x, wave.bottom())],
                    Stroke::new(1.0, Color32::from_white_alpha(12)),
                );
            }
        }
    }

    // The waveform, as loud as the region gain makes it.
    if let Some(peaks) = a.peaks.get().filter(|x| !x.is_empty()) {
        let gain = 10f32.powf(p.tracks[t].regions[r].params.gain_db / 20.0);
        let clip = ui.clip_rect();
        let n = peaks.len();
        let per_point = n as f32 / rect.width().max(1.0);
        let mut x = rect.left().max(clip.left()).floor();
        let right = rect.right().min(clip.right());
        while x < right {
            let lo = (((x - rect.left()) * per_point).max(0.0) as usize).min(n - 1);
            let hi = (((x + 1.0 - rect.left()) * per_point).ceil() as usize).clamp(lo + 1, n);
            let (min, max) = peaks[lo..hi]
                .iter()
                .fold((0.0f32, 0.0f32), |(a, b), (l, h)| (a.min(*l), b.max(*h)));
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
fn paint_marks(ui: &Ui, p: &Project, s: &UiState, at: (usize, usize), view: &Scale) {
    let Some(a) = flex_edit::audio_of(p, at.0, at.1) else {
        return;
    };
    let rect = view.rect;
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

/// What is under the pointer at `pt`.
fn hit(
    p: &Project,
    s: &UiState,
    (t, r): (usize, usize),
    view: &Scale,
    list: &[(f64, f64)],
    pt: Pos2,
) -> Option<Drag> {
    let a = flex_edit::audio_of(p, t, r)?;
    let near = |secs: f64| (view.x(secs) - pt.x).abs();
    let closest = |items: &mut dyn Iterator<Item = (usize, f64)>| {
        items
            .map(|(i, secs)| (i, near(secs)))
            .filter(|(_, d)| *d <= GRAB)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _)| i)
    };
    if s.audio_editor.edit_transients {
        if let Some(i) = closest(&mut list.iter().map(|x| x.1).enumerate()) {
            return Some(Drag::Transient(i));
        }
    } else if s.audio_editor.view == View::FlexTime {
        let markers: &[WarpPoint] = a.flex.as_ref().map_or(&[], |f| &f.markers);
        if let Some(i) = closest(&mut markers.iter().map(|m| m.dst).enumerate()) {
            return Some(Drag::Marker(i));
        }
    }
    // The anchor's handle is at the foot of the waveform.
    if pt.y > view.rect.bottom() - 10.0
        && near(crate::audio_editor::file_ops::anchor(p, (t, r))) <= GRAB
    {
        return Some(Drag::Anchor);
    }
    let (start, len) = a.part();
    let sr = f64::from(a.file.sample_rate.max(1));
    if near(start as f64 / sr) <= GRAB {
        Some(Drag::TrimStart)
    } else if near((start + len) as f64 / sr) <= GRAB {
        Some(Drag::TrimEnd)
    } else {
        None
    }
}

fn interact(
    ui: &Ui,
    p: &mut Project,
    s: &mut UiState,
    at: (usize, usize),
    view: &Scale,
    list: &[(f64, f64)],
    resp: &egui::Response,
) {
    let hover = resp
        .hover_pos()
        .and_then(|pt| hit(p, s, at, view, list, pt));
    if hover.is_some() || s.audio_editor.drag.is_some() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
    }
    if resp.drag_started() {
        let origin = ui.input(|i| i.pointer.press_origin());
        s.audio_editor.drag = origin.and_then(|pt| hit(p, s, at, view, list, pt));
        if s.audio_editor.drag.is_none() {
            if let Some(pt) = origin.filter(|pt| pt.y > view.rect.top() + RULER_H) {
                s.audio_editor.drag = Some(Drag::Select);
                s.audio_editor.select_from = view.secs(pt.x);
            }
        }
    }
    let Some(pt) = resp.interact_pointer_pos() else {
        return;
    };
    let secs = view.secs(pt.x);
    if let Some(drag) = s.audio_editor.drag {
        if resp.dragged() {
            match drag {
                Drag::Select => {
                    let from = s.audio_editor.select_from;
                    let (from, to) = (from.min(secs), from.max(secs));
                    crate::audio_editor::file_ops::select(p, s, at, from, to);
                }
                Drag::Anchor => {
                    let locked = s.audio_editor.lock_position;
                    crate::audio_editor::file_ops::move_anchor(p, at, secs, locked);
                }
                _ => {
                    s.flex.editor_dragging = true;
                    apply_drag(p, at, list, drag, secs);
                }
            }
        }
        if resp.drag_stopped() {
            s.audio_editor.drag = None;
            s.flex.editor_dragging = false;
        }
        return;
    }
    let flex_view = s.audio_editor.view == View::FlexTime;
    let delete = resp.secondary_clicked() || resp.double_clicked();
    match hit(p, s, at, view, list, pt) {
        Some(Drag::Marker(i)) if delete => {
            if let Some(f) = edit_of(p, at) {
                if flex_edit::remove_marker(&mut f.markers, i) {
                    p.song_rev += 1;
                    s.status = Some(tr("Flex: marker removed").into());
                }
            }
        }
        Some(Drag::Transient(i)) if resp.secondary_clicked() => {
            edit_transients(p, at, list, |times| {
                if i < times.len() {
                    times.remove(i);
                }
            });
        }
        None if resp.clicked() && s.audio_editor.edit_transients => {
            let edit = flex_edit::audio_of(p, at.0, at.1).and_then(|a| a.flex.as_ref());
            let src = edit.map_or(secs, |f| flex_edit::source_at(&f.markers, secs));
            edit_transients(p, at, list, |times| times.push(src));
        }
        None if resp.clicked() && flex_view && pt.y > view.rect.top() + RULER_H => {
            let lower = pt.y > (view.rect.top() + RULER_H + view.rect.bottom()) / 2.0;
            let near = f64::from(GRAB * 2.0) / view.pps;
            if add_marker(p, at, secs, near, list, lower).is_some() {
                s.status = Some(tr("Flex: marker added").into());
            }
        }
        None if resp.clicked() => s.audio_editor.selection = None,
        _ => {}
    }
}

fn apply_drag(p: &mut Project, (t, r): (usize, usize), list: &[(f64, f64)], drag: Drag, secs: f64) {
    let Some(a) = flex_edit::audio_of(p, t, r) else {
        return;
    };
    let sr = f64::from(a.file.sample_rate.max(1));
    let (start, len) = a.part();
    let (from, to) = (start as f64 / sr, (start + len) as f64 / sr);
    match drag {
        Drag::Anchor | Drag::Select => {}
        Drag::TrimStart => trim(p, (t, r), secs.min(to - MIN_LENGTH), to),
        Drag::TrimEnd => trim(p, (t, r), from, secs.max(from + MIN_LENGTH)),
        Drag::Marker(i) => {
            if let Some(f) = edit_of(p, (t, r)) {
                flex_edit::move_marker(&mut f.markers, i, secs);
                p.song_rev += 1;
            }
        }
        Drag::Transient(i) => {
            let edit = a.flex.as_ref();
            let src = edit.map_or(secs, |f| flex_edit::source_at(&f.markers, secs));
            // It stays between its neighbours, so the drag keeps hold of the same one.
            let low = i.checked_sub(1).and_then(|k| list.get(k));
            let low = low.map_or(0.0, |x| x.0 + 0.003);
            let high = list.get(i + 1).map_or(f64::MAX, |x| x.0 - 0.003);
            if low < high {
                edit_transients(p, (t, r), list, |times| {
                    if let Some(x) = times.get_mut(i) {
                        *x = src.clamp(low, high);
                    }
                });
            }
        }
    }
}
