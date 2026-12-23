//! What a pointer gesture in the lanes does, one function for each step of it: both interfaces
//! call these from their own press, move and release.
use super::{fade_for_drag, DragMode, TracksView, PENCIL_MIN_BARS};
use crate::model::{Project, TrackKind};

/// Whether region `r` of track `t` exists.
fn region_at(p: &Project, (t, r): (usize, usize)) -> Option<&crate::model::Region> {
    p.tracks.get(t)?.regions.get(r)
}

/// A click on a region: Shift or Command (`extend`) adds it to the selection or takes it out;
/// a plain click on a region that is selected makes it the primary one and keeps the rest.
pub fn click_region(p: &mut Project, v: &mut TracksView, (t, r): (usize, usize), extend: bool) {
    if extend {
        v.toggle(t, r);
    } else if !v.is_selected(t, r) {
        v.select_only(t, r);
    } else {
        v.make_primary(t, r);
    }
    p.selected_track = t;
}

/// The start of a drag, or a context click, on a region: it is selected, and a selection it is
/// part of stays.
pub fn grab_region(p: &mut Project, v: &mut TracksView, (t, r): (usize, usize)) {
    if !v.is_selected(t, r) {
        v.select_only(t, r);
    }
    p.selected_track = t;
}

/// A click on an empty stretch of a lane: its track is selected and no region. With
/// `context_bar` (a right click) the lane menu is opened for that track and bar.
pub fn click_lane(
    p: &mut Project,
    v: &mut TracksView,
    row: Option<usize>,
    context_bar: Option<f32>,
) {
    if let Some(row) = row {
        p.selected_track = row;
        if let Some(bar) = context_bar {
            v.lane_menu = Some((row, bar));
        }
    }
    v.clear_selection();
}

/// The bar (1-based, whole) at the beat `at`.
pub fn bar_of(p: &Project, at: f64) -> f32 {
    p.beats_to_bar(at).floor().max(0.0) as f32 + 1.0
}

/// A double click on an empty stretch of a Drummer track: a Drummer region there, as in Logic.
pub fn add_drummer_region(p: &mut Project, v: &mut TracksView, row: usize, at: f64) {
    if p.tracks
        .get(row)
        .is_none_or(|t| t.kind != TrackKind::Drummer)
    {
        return;
    }
    let bar = p.beats_to_bar(at).floor() as f32 + 1.0;
    if let Some(ri) = p.add_generated_region(row, true, bar) {
        p.selected_track = row;
        v.select_only(row, ri);
    }
}

// ------------------------------------------------------------------ moving regions

/// A drag of region `at` begins with the pointer at beat `beat`: every selected region moves
/// with it, and each remembers where it started.
pub fn begin_move(p: &Project, v: &mut TracksView, at: (usize, usize), beat: f64) {
    let Some(start) = region_at(p, at).map(|r| p.region_start_beats(r)) else {
        return;
    };
    v.grab_beats = beat - start;
    let mut group: Vec<(usize, usize, f64)> = v
        .selection()
        .into_iter()
        .filter_map(|(t, r)| Some((t, r, p.region_start_beats(region_at(p, (t, r))?))))
        .collect();
    if !group.iter().any(|g| (g.0, g.1) == at) {
        group.push((at.0, at.1, start));
    }
    v.group_drag = group;
}

/// The pointer of a drag of region `at` is at beat `beat`: the dragged regions follow.
pub fn move_to(
    p: &mut Project,
    v: &TracksView,
    at: (usize, usize),
    beat: f64,
    snap: impl Fn(f64) -> f64,
) {
    let Some(grabbed) = v.group_drag.iter().find(|g| (g.0, g.1) == at).map(|g| g.2) else {
        return;
    };
    let to = v
        .mooring
        .region_start((beat - v.grab_beats).max(0.0), grabbed, snap);
    let delta = to - grabbed;
    let moves: Vec<(usize, usize, f32)> = v
        .group_drag
        .iter()
        .map(|&(t, r, s0)| {
            let bar = p.beats_to_bar((s0 + delta).max(0.0)) as f32 + 1.0;
            (t, r, bar)
        })
        .collect();
    for (t, r, bar) in moves {
        if let Some(region) = p.tracks.get_mut(t).and_then(|t| t.regions.get_mut(r)) {
            region.start_bar = bar;
        }
    }
}

/// Whether region `ri` of track `ti` overlaps another region of the track.
pub fn overlaps_another(p: &Project, ti: usize, ri: usize) -> bool {
    let Some(region) = region_at(p, (ti, ri)) else {
        return false;
    };
    let (s, e) = (p.region_start_beats(region), p.region_end_beats(region));
    p.tracks[ti].regions.iter().enumerate().any(|(j, o)| {
        j != ri && p.region_start_beats(o) < e - 1e-9 && p.region_end_beats(o) > s + 1e-9
    })
}

/// The drag of region `at` ends: the regions change tracks when they were dragged up or down to
/// tracks that can hold them, No Overlap and Shuffle L and R move the other regions of the
/// track, and dropped on another audio region X-Fade crossfades them. Returns where `at` is now.
pub fn end_move(p: &mut Project, v: &mut TracksView, at: (usize, usize)) -> (usize, usize) {
    let group = std::mem::take(&mut v.group_drag);
    let offset = std::mem::take(&mut v.row_offset);
    let from: Vec<(usize, f64)> = group.iter().map(|&(t, _, s0)| (t, s0)).collect();
    let mut landed: Vec<(usize, usize)> = group.iter().map(|&(t, r, _)| (t, r)).collect();
    let mut now = at;
    if offset != 0 && super::offset_fits(p, &group, offset) {
        let moved = super::move_across(p, v, &landed, offset);
        if let Some(i) = landed.iter().position(|&l| l == at) {
            now = moved[i];
        }
        landed = moved;
    }
    crate::undertow::after_drop_from(p, &from, &landed, v.drag_mode);
    crossfade_after_drop(p, v.drag_mode, now);
    now
}

/// X-Fade, and the other modes' lack of it, on the region `at` that was just dropped.
pub(super) fn crossfade_after_drop(p: &mut Project, mode: DragMode, (ti, ri): (usize, usize)) {
    if p.tracks.get(ti).is_some_and(|t| t.kind == TrackKind::Audio) && overlaps_another(p, ti, ri) {
        p.tracks[ti].regions[ri].params.crossfade = mode == DragMode::XFade;
    }
}

/// A drag of the loop handle of region `at` with the pointer at beat `end_at` (snapped): the
/// region repeats up to there.
pub fn loop_to(p: &mut Project, (t, r): (usize, usize), end_at: f64) {
    let Some(end) = region_at(p, (t, r)).map(|x| p.region_end_beats(x)) else {
        return;
    };
    p.tracks[t].regions[r].params.loop_beats = (end_at - end).max(0.0) as f32;
}

// ------------------------------------------------------------------ the Pencil

/// Whether the Pencil draws on row `row`: a track that holds regions of notes.
pub fn pencil_takes(p: &Project, row: usize) -> bool {
    p.tracks
        .get(row)
        .is_some_and(|t| t.kind.has_regions() && t.kind != TrackKind::Audio)
}

/// The Pencil goes down on an empty stretch of `row` at beat `at` (snapped): a region one bar
/// long for a click, else one that the drag draws out. Returns whether a region was made.
pub fn pencil_press(p: &mut Project, v: &mut TracksView, row: usize, at: f64, click: bool) -> bool {
    if !pencil_takes(p, row) {
        return false;
    }
    let start_bar = p.beats_to_bar(at) as f32 + 1.0;
    let bar_len = if click { 1.0 } else { PENCIL_MIN_BARS };
    let Some(ri) = p.add_midi_region(row, start_bar, bar_len) else {
        return false;
    };
    p.selected_track = row;
    v.selected = Some((row, ri));
    if !click {
        v.pencil_drag = Some((row, ri));
    }
    true
}

/// The Pencil drags with the pointer at beat `end` (snapped).
pub fn pencil_to(p: &mut Project, v: &TracksView, end: f64) {
    let Some(at) = v.pencil_drag else {
        return;
    };
    let Some(start) = region_at(p, at).map(|r| p.region_start_beats(r)) else {
        return;
    };
    let len = (p.beats_to_bar(end) - p.beats_to_bar(start)) as f32;
    p.tracks[at.0].regions[at.1].len_bars = len.max(PENCIL_MIN_BARS);
}

// ------------------------------------------------------------------ the Fade tool

/// The Fade tool goes down on region `at` at beat `beat` and height `y` points, and the drag
/// begins: with `reshape` (Control-Shift) on a fade, its shape follows the pointer up and
/// down; without `remove` (Option) the left half of the region sets the fade in and the right
/// half the fade out, of every selected audio region when `at` is one of them.
pub fn fade_press(
    p: &Project,
    v: &mut TracksView,
    at: (usize, usize),
    (beat, y): (f64, f32),
    reshape: bool,
    remove: bool,
) {
    let Some(region) = region_at(p, at) else {
        return;
    };
    let (start, len) = (p.region_start_beats(region), p.region_len_beats(region));
    let targets = crate::ebbtide::targets(p, &v.selection(), at);
    if reshape && crate::swell::fade_at(p, at, beat).is_some() {
        v.swell_drag = crate::swell::begin(p, targets, at, y);
    } else if !remove {
        v.fade_drag = Some(beat < start + len / 2.0);
        v.fade_targets = targets;
    }
}

/// The Fade tool drags over region `at` with the pointer at beat `beat` and height `y`.
pub fn fade_to(p: &mut Project, v: &TracksView, at: (usize, usize), (beat, y): (f64, f32)) {
    if let Some(sw) = v.swell_drag.as_ref() {
        crate::swell::drag_to(p, sw, y);
    }
    let Some(fade_in) = v.fade_drag else {
        return;
    };
    let Some(region) = region_at(p, at) else {
        return;
    };
    let (start, len) = (p.region_start_beats(region), p.region_len_beats(region));
    let beats = fade_for_drag(beat, start, len, fade_in);
    crate::ebbtide::set_fade(p, &v.fade_targets, fade_in, beats);
}

/// The Fade tool lets go.
pub fn fade_end(v: &mut TracksView) {
    v.fade_drag = None;
    v.swell_drag = None;
    v.fade_targets.clear();
}

// ------------------------------------------------------------------ take folders

/// A swipe on a take row of the folder region `at` begins at `local` beats into the folder.
pub fn swipe_begin(p: &Project, v: &mut TracksView, at: (usize, usize), local: f32) {
    if let Some(folder) = region_at(p, at).and_then(|r| r.folder.as_ref()) {
        v.swipe = Some((folder.comp.clone(), local));
    }
}

/// The swipe goes to `local` beats on the row of take `take`: that stretch plays the take.
pub fn swipe_to(p: &mut Project, v: &TracksView, (t, r): (usize, usize), take: usize, local: f32) {
    let Some(region) = p.tracks.get_mut(t).and_then(|t| t.regions.get_mut(r)) else {
        return;
    };
    let (Some(folder), Some((was, from))) = (region.folder.as_mut(), v.swipe.as_ref()) else {
        return;
    };
    folder.comp = was.clone();
    folder.swipe(take, *from, local);
    folder.apply(&mut region.notes, &mut region.controls);
}

/// A click on the row of take `take` picks the whole take.
pub fn pick_take(p: &mut Project, (t, r): (usize, usize), take: usize) {
    let Some(region) = p.tracks.get_mut(t).and_then(|t| t.regions.get_mut(r)) else {
        return;
    };
    let Some(folder) = region.folder.as_mut() else {
        return;
    };
    let len = folder.len;
    folder.swipe(take, 0.0, len);
    folder.apply(&mut region.notes, &mut region.controls);
}

// ------------------------------------------------------------------ track height

/// The lower edge of track `i` is dragged so that its row would be `wanted` points high.
pub fn set_track_height(p: &mut Project, v: &TracksView, i: usize, wanted: f32) {
    if let Some(t) = p.tracks.get_mut(i) {
        let own = wanted - super::take_rows_height(t);
        t.height = (own / v.row_h).clamp(
            crate::model::Track::MIN_HEIGHT,
            crate::model::Track::MAX_HEIGHT,
        );
    }
}

// ------------------------------------------------------------------ Flex markers

/// How near (in points) the pointer must be to a Flex marker to take it.
const FLEX_GRAB_W: f32 = 6.0;

/// Where a region is on screen, along the song.
#[derive(Clone, Copy, Debug)]
pub struct Span {
    pub left: f32,
    pub width: f32,
}

/// The Flex marker of region `at` under screen x `x` (within a few points), and the length of
/// the sound it plays, in seconds. `full` is where the region is.
pub fn flex_marker_under(
    p: &Project,
    at: (usize, usize),
    full: Span,
    x: f32,
) -> Option<(usize, f64)> {
    let a = region_at(p, at)?.audio.as_ref()?;
    let f = a.flex.as_ref()?;
    // The scale is the length of the Flex result, not of the file it replaces: after a drag
    // the sound is longer (or shorter) than the original.
    let (from, secs) = crate::flex_edit::shown_span(a);
    let per_sec = f64::from(full.width) / secs;
    if per_sec <= 0.0 {
        return None;
    }
    let dst = from + f64::from(x - full.left) / per_sec;
    crate::flex_edit::marker_near(&f.markers, dst, f64::from(FLEX_GRAB_W) / per_sec)
        .map(|i| (i, secs))
}

/// A double click on region `at` with Flex Time: on a marker it removes it, elsewhere it adds
/// one where the pointer is (Logic: click to add a Flex marker, double-click it to remove it).
/// The message to show when the edit changed.
pub fn flex_double_click(
    p: &mut Project,
    (t, r): (usize, usize),
    full: Span,
    x: f32,
) -> Option<&'static str> {
    let a = p.tracks.get_mut(t)?.regions.get_mut(r)?.audio.as_mut()?;
    let (from, secs) = crate::flex_edit::shown_span(a);
    let f = a.flex.as_mut()?;
    let per_sec = f64::from(full.width) / secs;
    if per_sec <= 0.0 {
        return None;
    }
    let dst = from + (f64::from(x - full.left) / per_sec).clamp(0.0, secs);
    if let Some(i) =
        crate::flex_edit::marker_near(&f.markers, dst, f64::from(FLEX_GRAB_W) / per_sec)
    {
        return crate::flex_edit::remove_marker(&mut f.markers, i)
            .then_some("Flex: marker removed");
    }
    let src = crate::flex_edit::source_at(&f.markers, dst);
    crate::flex_edit::add_marker(&mut f.markers, src, dst)
        .is_some()
        .then_some("Flex: marker added")
}

/// The dragged Flex marker `marker` follows the pointer at `x`; `secs` is the length of the
/// sound when it was grabbed. The sound is made when the drag ends.
pub fn drag_flex_marker(
    p: &mut Project,
    (t, r): (usize, usize),
    (marker, secs): (usize, f64),
    full: Span,
    x: f32,
) {
    let Some(a) = p
        .tracks
        .get_mut(t)
        .and_then(|t| t.regions.get_mut(r))
        .and_then(|r| r.audio.as_mut())
    else {
        return;
    };
    let (from, _) = crate::flex_edit::shown_span(a);
    let dst = from + f64::from((x - full.left) / full.width) * secs;
    if let Some(f) = a.flex.as_mut() {
        crate::flex_edit::move_marker(&mut f.markers, marker, dst);
    }
}

// ------------------------------------------------------------------ the rubber band

/// The Pointer's box over empty lanes, from beat `beats.0` to `beats.1` and from `band.0` to
/// `band.1` points down the rows `rows` (see [`super::row_layout`]): selects the regions it
/// touches, together with `base`, the ones selected before when Shift or Command is held. The
/// track of the first one becomes the selected track.
pub fn rubber_select(
    p: &mut Project,
    v: &mut TracksView,
    rows: &[(f32, f32)],
    beats: (f64, f64),
    band: (f32, f32),
    base: &[(usize, usize)],
) {
    let mut picked = base.to_vec();
    for (t, (track, &(top, height))) in p.tracks.iter().zip(rows).enumerate() {
        let bottom = top + height - super::take_rows_height(track);
        if height <= 0.0 || top >= band.1 || bottom <= band.0 {
            continue;
        }
        for (r, region) in track.regions.iter().enumerate() {
            if p.region_start_beats(region) < beats.1
                && p.region_end_beats(region) > beats.0
                && !picked.contains(&(t, r))
            {
                picked.push((t, r));
            }
        }
    }
    v.select_many(&picked);
    if let Some(&(t, _)) = picked.first() {
        p.selected_track = t;
    }
}
