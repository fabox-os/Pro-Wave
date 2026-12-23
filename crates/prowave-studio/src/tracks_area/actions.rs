//! The commands of the Tracks area on the selection and the view, and the Snap step.
use super::{Snap, TracksView};
use crate::model::{Project, Region};

pub fn delete_selected(p: &mut Project, v: &mut TracksView) {
    let mut sel = v.selection();
    if sel.is_empty() {
        return;
    }
    // Highest index first on each track, so the ones still to go keep their numbers.
    sel.sort_unstable();
    sel.reverse();
    // In a Shuffle mode the others close up over the places that are left.
    crate::undertow::close_deleted(p, &sel, v.drag_mode);
    for (t, r) in sel {
        if let Some(track) = p.tracks.get_mut(t) {
            if r < track.regions.len() {
                track.regions.remove(r);
            }
        }
    }
    v.clear_selection();
    p.song_rev += 1;
}

pub fn repeat_selected(p: &mut Project, v: &mut TracksView) {
    let mut made = Vec::new();
    for (t, r) in v.selection() {
        let Some(src) = p.tracks.get(t).and_then(|tr| tr.regions.get(r)).cloned() else {
            continue;
        };
        let track = &mut p.tracks[t];
        track.regions.push(Region {
            start_bar: src.start_bar + src.len_bars,
            ..src
        });
        made.push((t, track.regions.len() - 1));
    }
    if !made.is_empty() {
        v.select_many(&made);
        p.song_rev += 1;
    }
}

pub fn set_locators_by_region(p: &mut Project, v: &TracksView) {
    // The span from the start of the first selected region to the end of the last one.
    let span = v
        .selection()
        .into_iter()
        .filter_map(|(t, r)| p.tracks.get(t)?.regions.get(r))
        .map(|reg| (p.region_start_beats(reg), p.region_end_beats(reg)))
        .fold(None, |acc: Option<(f64, f64)>, (s, e)| match acc {
            None => Some((s, e)),
            Some((a, b)) => Some((a.min(s), b.max(e))),
        });
    if let Some((start, end)) = span {
        p.cycle_start = start;
        p.cycle_end = end;
        p.cycle = true;
    }
}

pub fn zoom_to_fit(p: &Project, v: &mut TracksView, lanes_w: f32) {
    let end = p
        .tracks
        .iter()
        .flat_map(|t| t.regions.iter())
        .map(|r| r.start_bar - 1.0 + r.len_bars)
        .fold(0.0f32, f32::max);
    if end > 0.0 {
        v.bar_w = ((lanes_w - 20.0) / end).clamp(BAR_W.0, BAR_W.1);
        v.scroll_x = 0.0;
    }
}

/// Snap step in beats (quarter notes) for the current setting and zoom. `beat_px` is pixels
/// per quarter note; `beat_unit` is the signature's beat in quarter notes (0.5 in 6/8), so
/// Beat snaps to eighths in x/8 as in Logic. Divisions stay 16th notes.
pub fn snap_step(snap: Snap, beat_px: f32, beats_per_bar: f64, beat_unit: f64) -> f64 {
    match snap {
        Snap::Smart if beat_px >= 48.0 => 0.25,
        Snap::Smart if beat_px * beat_unit as f32 >= 12.0 => beat_unit,
        Snap::Smart => beats_per_bar,
        Snap::Bar => beats_per_bar,
        Snap::Beat => beat_unit,
        Snap::Division => 0.25,
        Snap::Ticks => 1.0 / 960.0,
    }
}

pub fn snap_to(b: f64, step: f64) -> f64 {
    (b / step).round() * step
}

/// The narrowest and widest a bar gets with the wheel, a pinch and Zoom In and Out, in points.
pub const BAR_W: (f32, f32) = (6.0, 600.0);

/// Scales the lanes by `factor` along the song, keeping the beat `from_left` points right of
/// their left edge where it is. `bpb` is the quarter notes a bar is counted as.
pub fn zoom_around(v: &mut TracksView, bpb: f64, from_left: f32, factor: f32) {
    let beat_at = (from_left + v.scroll_x) / (v.bar_w / bpb as f32);
    v.bar_w = (v.bar_w * factor).clamp(BAR_W.0, BAR_W.1);
    v.scroll_x = beat_at * (v.bar_w / bpb as f32) - from_left;
}

/// The wheel over the Tracks area moved by `delta` points, `from_left` points right of the
/// lanes' left edge: it scrolls; with Shift along the song; with Command or Control it zooms
/// along the song around the pointer. Call [`clamp_scroll`] after.
pub fn wheel(
    v: &mut TracksView,
    bpb: f64,
    from_left: f32,
    (dx, dy): (f32, f32),
    (command, shift): (bool, bool),
) {
    if command && dy != 0.0 {
        zoom_around(v, bpb, from_left, 1.0 + dy * 0.003);
    } else if shift {
        v.scroll_x -= dy + dx;
    } else {
        v.scroll_x -= dx;
        v.scroll_y -= dy;
    }
}

/// The furthest down the rows `rows` (see [`super::row_layout`]) scroll in lanes `view_h` high.
pub fn scroll_limit(rows: &[(f32, f32)], view_h: f32) -> f32 {
    let content_h = rows.last().map_or(0.0, |(top, h)| top + h);
    (content_h - view_h + 40.0).max(0.0)
}

/// Keeps the scroll position within the song and the tracks.
pub fn clamp_scroll(v: &mut TracksView, rows: &[(f32, f32)], view_h: f32) {
    v.scroll_y = v.scroll_y.clamp(0.0, scroll_limit(rows, view_h));
    v.scroll_x = v.scroll_x.clamp(0.0, 1000.0 * v.bar_w);
}

/// Catch Playhead: pages the view along the song when the playhead leaves it.
pub fn catch_playhead(v: &mut TracksView, p: &Project, beat_px: f32, view_w: f32) {
    if v.catch && p.playing {
        let px = p.position_beats as f32 * beat_px - v.scroll_x;
        if px > view_w - 30.0 || px < 0.0 {
            v.scroll_x = (p.position_beats as f32 * beat_px - view_w * 0.1).max(0.0);
        }
    }
}
