//! What the tools of the tool menu do to regions: Eraser, Text, Scissors, Glue, Mute, Zoom,
//! Flex, Gain, Slide and Rotate. Both interfaces call these from their own pointer events.
use super::{delete_selected, TrackTool, TracksView};
use crate::i18n::tr;
use crate::model::{Project, MAX_REGION_GAIN, MIN_REGION_GAIN};
use crate::tracks_content::{refusal, rotated, rotated_audio, slid, slid_audio, ContentDrag};
use crate::tracks_tools::GainDrag;

/// The narrowest and widest a bar can be, and a track can be, when zooming with the Zoom tool.
const BAR_W: (f32, f32) = (6.0, 600.0);
const ROW_H: (f32, f32) = (40.0, 400.0);
/// Zooms that can be stepped back from.
const MOST_ZOOMS: usize = 16;
/// The longest region name the Text tool takes.
pub const MOST_NAME: usize = 128;
/// The widest a Flex marker is found under the pointer, in points.
const MARKER_REACH: f32 = 6.0;

/// A change that waits until the regions have been drawn, as it adds or removes some.
#[derive(Debug, PartialEq)]
pub enum Pending {
    Delete,
    Split {
        at: f64,
        targets: Vec<(usize, usize)>,
        equal: bool,
    },
    Glue(usize, usize),
}

/// The regions a tool works on: the selection when the clicked region is in it.
pub fn targets(v: &TracksView, at: (usize, usize)) -> Vec<(usize, usize)> {
    if v.is_selected(at.0, at.1) {
        v.selection()
    } else {
        vec![at]
    }
}

/// A click of `tool` on region `at` at beat `beat` (snapped); `equal` is Option, which makes
/// the Scissors cut again every time the same length further on. Sets `changed` when the song
/// changed, or leaves in `pending` what to do once every region is drawn.
#[allow(clippy::too_many_arguments)]
pub fn click(
    tool: TrackTool,
    p: &mut Project,
    v: &mut TracksView,
    at: (usize, usize),
    beat: f64,
    equal: bool,
    pending: &mut Option<Pending>,
    changed: &mut bool,
) {
    let (t, r) = at;
    if p.tracks.get(t).and_then(|x| x.regions.get(r)).is_none() {
        return;
    }
    match tool {
        TrackTool::Eraser => {
            if !v.is_selected(t, r) {
                v.select_only(t, r);
            }
            p.selected_track = t;
            *pending = Some(Pending::Delete);
        }
        TrackTool::Mute => {
            let mute = !p.tracks[t].regions[r].params.mute;
            for (t, r) in targets(v, at) {
                if let Some(x) = p.tracks.get_mut(t).and_then(|t| t.regions.get_mut(r)) {
                    x.params.mute = mute;
                }
            }
            *changed = true;
        }
        TrackTool::Scissors => {
            *pending = Some(Pending::Split {
                at: beat,
                targets: targets(v, at),
                equal,
            });
        }
        TrackTool::Glue => *pending = Some(Pending::Glue(t, r)),
        TrackTool::Text => {
            v.select_only(t, r);
            v.tools.renaming = Some((t, r, p.tracks[t].regions[r].name.clone()));
        }
        _ => {}
    }
}

/// Does what a tool left for after the regions were drawn. `true` when the song changed.
pub fn apply(
    pending: Pending,
    p: &mut Project,
    v: &mut TracksView,
    status: &mut Option<String>,
) -> bool {
    match pending {
        Pending::Delete => {
            delete_selected(p, v);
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

// ------------------------------------------------------------------ Gain

/// The Gain tool begins a drag on region `at` with the pointer at height `from_y`.
pub fn gain_begin(p: &Project, v: &mut TracksView, at: (usize, usize), from_y: Option<f32>) {
    let items: Vec<_> = targets(v, at)
        .into_iter()
        .filter_map(|(t, r)| {
            let x = p.tracks.get(t)?.regions.get(r)?;
            x.audio.as_ref().map(|_| (t, r, x.params.gain_db))
        })
        .collect();
    v.tools.gain = from_y.map(|from_y| GainDrag { from_y, items });
}

/// Dragging up or down changes the region gain, 0.1 dB a point. The gain to show, of region
/// `at`.
pub fn gain_to(p: &mut Project, v: &TracksView, at: (usize, usize), y: f32) -> Option<f32> {
    let drag = v.tools.gain.as_ref()?;
    let by = ((drag.from_y - y).round()) * 0.1;
    let mut shown = None;
    for &(t, r, was) in &drag.items {
        let Some(x) = p.tracks.get_mut(t).and_then(|t| t.regions.get_mut(r)) else {
            continue;
        };
        x.params.gain_db = (was + by).clamp(MIN_REGION_GAIN, MAX_REGION_GAIN);
        if (t, r) == at {
            shown = Some(x.params.gain_db);
        }
    }
    shown
}

// ------------------------------------------------------------------ Slide and Rotate

/// The Slide or Rotate tool begins a drag on region `at` with the pointer at beat `from`.
pub fn content_begin(
    p: &Project,
    v: &mut TracksView,
    status: &mut Option<String>,
    at: (usize, usize),
    from: Option<f64>,
) -> bool {
    let Some(region) = p.tracks.get(at.0).and_then(|t| t.regions.get(at.1)) else {
        return false;
    };
    if let Some(message) = refusal(region) {
        *status = Some(message.into());
        return false;
    }
    if let Some(from_beat) = from {
        v.tools.content = Some(ContentDrag {
            at,
            from_beat,
            was: Box::new(region.clone()),
            moved: 0.0,
        });
    }
    true
}

/// The Slide and Rotate tools: dragging moves what is in the region while its edges stay put.
/// Slide shows other parts of the recording; Rotate brings what leaves one end in at the other.
/// `pointer` is the beat under the pointer, `done` whether the button was let go. Returns how
/// far the content has moved, to show it.
#[allow(clippy::too_many_arguments)]
pub fn content_to(
    p: &mut Project,
    v: &mut TracksView,
    status: &mut Option<String>,
    at: (usize, usize),
    rotate: bool,
    pointer: Option<f64>,
    snap: &dyn Fn(f64) -> f64,
    done: bool,
    changed: &mut bool,
) -> Option<f64> {
    let (t, r) = at;
    let mut drag = v.tools.content.take_if(|d| d.at == at)?;
    p.tracks.get(t).and_then(|t| t.regions.get(r))?;
    if let Some(beat) = pointer {
        drag.moved = snap(beat) - snap(drag.from_beat);
    }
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
    if done {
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
    Some(shown)
}

// ------------------------------------------------------------------ Flex

/// Whether region `at` plays through Flex.
pub fn has_flex(p: &Project, (t, r): (usize, usize)) -> bool {
    p.tracks
        .get(t)
        .and_then(|t| t.regions.get(r))
        .and_then(|r| r.audio.as_ref())
        .is_some_and(|a| a.flex.is_some())
}

/// Makes a Flex marker at `x` unless one is there, turning Flex Time on for the region first.
/// `full` is where the region is. `false` when the region has no audio that can be flexed.
pub fn flex_marker(
    p: &mut Project,
    (t, r): (usize, usize),
    full: super::Span,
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
    let per_sec = f64::from(full.width) / secs;
    if per_sec <= 0.0 {
        return false;
    }
    let dst = from + (f64::from(x - full.left) / per_sec).clamp(0.0, secs);
    let reach = f64::from(MARKER_REACH) / per_sec;
    if crate::flex_edit::marker_near(&f.markers, dst, reach).is_none() {
        let src = crate::flex_edit::source_at(&f.markers, dst);
        if crate::flex_edit::add_marker(&mut f.markers, src, dst).is_some() {
            *changed = true;
        }
    }
    true
}

// ------------------------------------------------------------------ Text

/// Gives region `at` the name typed with the Text tool. `true` when the name changed.
pub fn rename_region(p: &mut Project, (t, r): (usize, usize), name: &str) -> bool {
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

// ------------------------------------------------------------------ Zoom

/// The Zoom tool's click: back to the view before the last zoom.
pub fn zoom_back(v: &mut TracksView) {
    if let Some([bar_w, row_h, x, y]) = v.tools.zoom_back.pop() {
        (v.bar_w, v.row_h, v.scroll_x, v.scroll_y) = (bar_w, row_h, x, y);
    }
}

/// The Zoom tool's drag: scrolls and scales so that the rectangle `size` points large, `into`
/// points from the top left of the lanes (`lanes` points large), fills them.
pub fn zoom_to(v: &mut TracksView, lanes: (f32, f32), into: (f32, f32), size: (f32, f32)) {
    if v.tools.zoom_back.len() >= MOST_ZOOMS {
        v.tools.zoom_back.remove(0);
    }
    v.tools
        .zoom_back
        .push([v.bar_w, v.row_h, v.scroll_x, v.scroll_y]);
    zoom_into(v, lanes, into, size);
}

/// [`zoom_to`] without remembering the view left.
pub fn zoom_into(v: &mut TracksView, lanes: (f32, f32), into: (f32, f32), size: (f32, f32)) {
    let wide = (v.bar_w * lanes.0 / size.0.max(1.0)).clamp(BAR_W.0, BAR_W.1);
    v.scroll_x = (v.scroll_x + into.0) * wide / v.bar_w;
    v.bar_w = wide;
    // A drag along one row keeps the track height.
    if size.1 > 12.0 {
        let high = (v.row_h * lanes.1 / size.1).clamp(ROW_H.0, ROW_H.1);
        v.scroll_y = (v.scroll_y + into.1) * high / v.row_h;
        v.row_h = high;
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::model::TrackKind;

    #[test]
    fn a_content_drag_survives_the_other_regions_being_drawn() {
        let mut p = Project::empty();
        let t = p.add_track(TrackKind::Instrument);
        p.add_midi_region(t, 1.0, 1.0).unwrap();
        p.add_midi_region(t, 3.0, 1.0).unwrap();
        let mut v = TracksView::default();
        let (mut status, mut changed) = (None, false);
        assert!(content_begin(&p, &mut v, &mut status, (t, 0), Some(0.0)));
        let mut drag_to = |p: &mut Project, v: &mut TracksView, r: usize| {
            let snap = |beat| beat;
            content_to(
                p,
                v,
                &mut status,
                (t, r),
                false,
                Some(1.0),
                &snap,
                false,
                &mut changed,
            )
        };
        // The old interface asks every region it draws, not only the dragged one.
        for _frame in 0..2 {
            assert_eq!(drag_to(&mut p, &mut v, 0), Some(1.0));
            assert_eq!(drag_to(&mut p, &mut v, 1), None);
        }
    }
}
