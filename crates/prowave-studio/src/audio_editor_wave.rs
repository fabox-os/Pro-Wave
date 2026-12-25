//! The Audio Track Editor's waveform: a bar ruler, the trim edges, transient markers and Flex
//! markers, and what the pointer does with them. Times here are seconds into the file the
//! region plays (the made sound of a Flex edit).
use crate::audio_editor::file_ops;
use crate::audio_editor::View;
use crate::flex_edit;
use crate::flex_edit::FlexEdit;
use crate::i18n::tr;
pub use crate::model::Project;
use crate::waker::Waker;
use crate::ViewState;
use prowave_engine::WarpPoint;

mod view;
pub use view::{bars, column, fit, BarLine, Wave};

/// The shortest region a trim leaves, in seconds.
pub const MIN_LENGTH: f64 = 0.02;
/// The height of the ruler over the waveform, in points.
pub const RULER_H: f32 = 16.0;
/// How near the pointer has to be to take hold of an edge or a marker, in points.
pub const GRAB: f32 = 5.0;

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

/// The region's Flex edit, made (neutral) when it has none.
pub fn edit_of(p: &mut Project, (t, r): (usize, usize)) -> Option<&mut FlexEdit> {
    let mode = flex_edit::audio_of(p, t, r)?
        .flex
        .as_ref()
        .map(|f| f.mode)
        .unwrap_or_default();
    flex_edit::set_mode(p, t, r, mode);
    p.tracks[t].regions[r].audio.as_mut()?.flex.as_mut()
}

/// Puts a Flex marker on the moment playing at `dst`. With `anchors`, the transients before
/// and after are pinned where they play, so only the sound between them stretches (Logic:
/// clicking in the lower half of the waveform). A click near a transient takes it.
pub fn add_marker(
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

/// The transients of the region as they play (seconds into its file), and as moments of the
/// recording. Empty while the recording is still being read.
pub fn transients(
    s: &mut ViewState,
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

/// Whether the waveform shows transient markers: in Flex Time and while editing them.
pub fn shows_transients(s: &ViewState) -> bool {
    s.audio_editor.view == View::FlexTime || s.audio_editor.edit_transients
}

/// Changes the recording's transients (`change` gets them in source seconds, in order).
pub fn edit_transients(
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

/// What is under the pointer at `(x, y)`.
pub fn hit(
    p: &Project,
    s: &ViewState,
    (t, r): (usize, usize),
    view: &Wave,
    list: &[(f64, f64)],
    (x, y): (f32, f32),
) -> Option<Drag> {
    let a = flex_edit::audio_of(p, t, r)?;
    let near = |secs: f64| (view.x(secs) - x).abs();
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
    if y > view.bottom - 10.0 && near(file_ops::anchor(p, (t, r))) <= GRAB {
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

/// A drag begins where the button went down, at `origin`: on a handle or a marker, else a
/// new selection when below the ruler.
pub fn drag_start(
    p: &Project,
    s: &mut ViewState,
    at: (usize, usize),
    view: &Wave,
    list: &[(f64, f64)],
    origin: (f32, f32),
) {
    s.audio_editor.drag = hit(p, s, at, view, list, origin);
    if s.audio_editor.drag.is_none() && origin.1 > view.top + RULER_H {
        s.audio_editor.drag = Some(Drag::Select);
        s.audio_editor.select_from = view.secs(origin.0);
    }
}

/// The drag under way went on to `x`.
pub fn drag_to(
    p: &mut Project,
    s: &mut ViewState,
    at: (usize, usize),
    view: &Wave,
    list: &[(f64, f64)],
    x: f32,
) {
    let Some(drag) = s.audio_editor.drag else {
        return;
    };
    let secs = view.secs(x);
    match drag {
        Drag::Select => {
            let from = s.audio_editor.select_from;
            let (from, to) = (from.min(secs), from.max(secs));
            file_ops::select(p, s, at, from, to);
        }
        Drag::Anchor => {
            let locked = s.audio_editor.lock_position;
            file_ops::move_anchor(p, at, secs, locked);
        }
        _ => {
            s.flex.editor_dragging = true;
            apply_drag(p, at, list, drag, secs);
        }
    }
}

pub fn drag_end(s: &mut ViewState) {
    s.audio_editor.drag = None;
    s.flex.editor_dragging = false;
}

/// A click without a drag: `secondary` with the right button, `double` the second of two.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Click {
    pub secondary: bool,
    pub double: bool,
}

/// What a click at `(x, y)` does: delete or add a marker or a transient, or drop the
/// selection.
pub fn click(
    p: &mut Project,
    s: &mut ViewState,
    at: (usize, usize),
    view: &Wave,
    list: &[(f64, f64)],
    (x, y): (f32, f32),
    click: Click,
) {
    let secs = view.secs(x);
    let flex_view = s.audio_editor.view == View::FlexTime;
    let delete = click.secondary || click.double;
    let primary = !click.secondary;
    match hit(p, s, at, view, list, (x, y)) {
        Some(Drag::Marker(i)) if delete => {
            if let Some(f) = edit_of(p, at) {
                if flex_edit::remove_marker(&mut f.markers, i) {
                    p.song_rev += 1;
                    s.status = Some(tr("Flex: marker removed").into());
                }
            }
        }
        Some(Drag::Transient(i)) if click.secondary => {
            edit_transients(p, at, list, |times| {
                if i < times.len() {
                    times.remove(i);
                }
            });
        }
        None if primary && s.audio_editor.edit_transients => {
            let edit = flex_edit::audio_of(p, at.0, at.1).and_then(|a| a.flex.as_ref());
            let src = edit.map_or(secs, |f| flex_edit::source_at(&f.markers, secs));
            edit_transients(p, at, list, |times| times.push(src));
        }
        None if primary && flex_view && y > view.top + RULER_H => {
            let lower = y > (view.top + RULER_H + view.bottom) / 2.0;
            let near = f64::from(GRAB * 2.0) / view.pps;
            if add_marker(p, at, secs, near, list, lower).is_some() {
                s.status = Some(tr("Flex: marker added").into());
            }
        }
        None if primary => s.audio_editor.selection = None,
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
