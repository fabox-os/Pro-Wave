//! Gestures that change what a track holds or where the tracks are: dragging a region's edge,
//! Option-dragging a copy of it, dragging it to another track, and dragging a track header.
use super::{begin_move, forget_track_indexes, TracksView};
use crate::model::{Project, Region};
use crate::region_edit::{cut_notes, editable, fits};
use crate::ViewState;

/// The shortest a region's edge can be dragged to, in quarter notes (a sixteenth).
pub const MIN_RESIZE: f64 = 0.25;

/// A drag of a region's left or right edge.
#[derive(Clone)]
pub struct Resize {
    pub at: (usize, usize),
    pub left: bool,
    /// The region as it was when the drag began: every step is worked out from it, so dragging
    /// back and forth loses nothing.
    original: Region,
}

/// Whether the edges of region `(t, r)` can be dragged: not a Flex region (its sound is made
/// from the whole recording) and not a take folder (flatten it first).
pub fn can_resize(p: &Project, (t, r): (usize, usize)) -> bool {
    p.tracks
        .get(t)
        .and_then(|t| t.regions.get(r))
        .is_some_and(|r| editable(r) && r.folder.is_none())
}

/// The left (`left`) or right edge of region `at` is taken. Returns whether it can be dragged.
pub fn resize_begin(p: &mut Project, v: &mut TracksView, at: (usize, usize), left: bool) -> bool {
    if !can_resize(p, at) {
        return false;
    }
    super::grab_region(p, v, at);
    v.resize = Some(Resize {
        at,
        left,
        original: p.tracks[at.0].regions[at.1].clone(),
    });
    true
}

/// The edge being dragged is at beat `beat` (snapped).
pub fn resize_to(p: &mut Project, v: &TracksView, beat: f64) {
    let Some(Resize { at, left, original }) = v.resize.as_ref() else {
        return;
    };
    let region = if *left {
        left_edge(p, original, beat)
    } else {
        right_edge(p, original, beat)
    };
    if let Some(slot) = p.tracks.get_mut(at.0).and_then(|t| t.regions.get_mut(at.1)) {
        if slot.start_bar != region.start_bar || slot.len_bars != region.len_bars {
            *slot = region;
            p.song_rev += 1;
        }
    }
}

/// The edge is let go.
pub fn resize_end(v: &mut TracksView) {
    v.resize = None;
}

/// Sets where `r` lies, from beat `start` to beat `end`.
fn place(p: &Project, r: &mut Region, start: f64, end: f64) {
    let bar = p.beats_to_bar(start);
    r.start_bar = bar as f32 + 1.0;
    r.len_bars = (p.beats_to_bar(end) - bar) as f32;
    let beats = (end - start) as f32;
    r.params.fade_in = r.params.fade_in.min(beats);
    r.params.fade_out = r.params.fade_out.min(beats);
}

/// `original` with its right edge at `beat`. Notes past the new end stay in the region and are
/// kept from sounding by Clip Length, so dragging the edge back brings them back.
fn right_edge(p: &Project, original: &Region, beat: f64) -> Region {
    let start = p.region_start_beats(original);
    let mut end = beat.max(start + MIN_RESIZE);
    let mut region = original.clone();
    if let Some(a) = region.audio.as_mut() {
        let map = p.tempo_map();
        let rate = f64::from(a.file.sample_rate);
        let from = map.seconds_at(start);
        let wanted = ((map.seconds_at(end) - from) * rate).round().max(1.0) as u64;
        let (part_start, part_len) = a.part();
        // A reversed region ends on the first frame of its part, the others on the last.
        let most = if original.params.reverse {
            part_start + part_len
        } else {
            a.file.frames - part_start
        };
        let frames = wanted.min(most);
        if wanted > most {
            end = map.beat_at(from + frames as f64 / rate);
        }
        if original.params.reverse {
            a.start_frame = part_start + part_len - frames;
        }
        a.len_frames = Some(frames);
    }
    place(p, &mut region, start, end);
    let len = (end - start) as f32;
    if region.audio.is_none() && region.notes.iter().any(|n| n.start + n.len > len + 1e-4) {
        region.params.midi.clip_length = true;
    }
    region
}

/// `original` with its left edge at `beat`: what it holds keeps its place in the song. Notes
/// before the new start are left out, as Split leaves them out of the right piece.
fn left_edge(p: &Project, original: &Region, beat: f64) -> Region {
    let (old, end) = (p.region_start_beats(original), p.region_end_beats(original));
    let mut start = beat.clamp(0.0, (end - MIN_RESIZE).max(0.0));
    let mut region = original.clone();
    if let Some(a) = region.audio.as_mut() {
        let map = p.tempo_map();
        let rate = f64::from(a.file.sample_rate);
        let (part_start, part_len) = a.part();
        // The frames before the part that the start can move back into.
        let before = if original.params.reverse {
            a.file.frames - (part_start + part_len)
        } else {
            part_start
        };
        let from = map.seconds_at(old);
        let wanted = ((map.seconds_at(start) - from) * rate).round() as i64;
        let delta = wanted.clamp(-(before as i64), part_len as i64 - 1);
        if delta != wanted {
            start = map.beat_at(from + delta as f64 / rate);
        }
        if !original.params.reverse {
            a.start_frame = part_start.saturating_add_signed(delta);
        }
        a.len_frames = Some(part_len.saturating_add_signed(-delta));
    }
    let delta = (start - old) as f32;
    if delta >= 0.0 {
        let (_, _, notes, controls) = cut_notes(&original.notes, &original.controls, delta);
        region.notes = notes;
        region.controls = controls;
        region.auto = original.auto.split(f64::from(delta)).1;
    } else {
        for n in &mut region.notes {
            n.start -= delta;
        }
        for c in &mut region.controls {
            c.start -= delta;
        }
        region.auto = Default::default();
        region.auto.join(&original.auto, f64::from(-delta));
    }
    place(p, &mut region, start, end);
    region
}

// ------------------------------------------------------------------ copy-drag

/// An Option-drag of region `at` begins with the pointer at beat `beat`: copies of the selected
/// regions are made and dragged, and the originals stay. Returns the copy of `at`.
pub fn copy_begin(
    p: &mut Project,
    v: &mut TracksView,
    at: (usize, usize),
    beat: f64,
) -> Option<(usize, usize)> {
    super::grab_region(p, v, at);
    let mut picked = v.selection();
    if !picked.contains(&at) {
        picked.push(at);
    }
    picked.sort_unstable();
    v.copies.clear();
    for (t, r) in picked {
        let Some(copy) = p.tracks.get(t).and_then(|x| x.regions.get(r)).cloned() else {
            continue;
        };
        p.tracks[t].regions.push(copy);
        v.copies.push(((t, p.tracks[t].regions.len() - 1), (t, r)));
    }
    let grabbed = v.copies.iter().find(|c| c.1 == at)?.0;
    let made: Vec<(usize, usize)> = v.copies.iter().map(|c| c.0).collect();
    v.select_many(&made);
    begin_move(p, v, grabbed, beat);
    p.song_rev += 1;
    Some(grabbed)
}

/// The end of a copy-drag of the copy `at`, after nothing moved takes the copies away again.
pub fn copy_end(p: &mut Project, v: &mut TracksView, at: (usize, usize)) {
    let stayed = v.row_offset == 0
        && v.group_drag.iter().all(|&(t, r, start)| {
            p.tracks
                .get(t)
                .and_then(|x| x.regions.get(r))
                .is_some_and(|x| (p.region_start_beats(x) - start).abs() < 1e-6)
        });
    let mut copies = std::mem::take(&mut v.copies);
    if !stayed {
        super::end_move(p, v, at);
        return;
    }
    v.group_drag.clear();
    // Each track's copies are at its end: the last first, so the earlier indexes stay.
    copies.sort_unstable_by_key(|c| std::cmp::Reverse(c.0));
    let originals: Vec<(usize, usize)> = copies.iter().map(|c| c.1).collect();
    for ((t, r), _) in copies {
        if p.tracks.get(t).is_some_and(|x| r < x.regions.len()) {
            p.tracks[t].regions.remove(r);
        }
    }
    v.select_many(&originals);
    p.song_rev += 1;
}

// ------------------------------------------------------------------ across tracks

/// The tracks that have a row: all but those inside a folded stack.
pub fn visible_tracks(p: &Project) -> Vec<usize> {
    (0..p.tracks.len())
        .filter(|&i| !p.hidden_by_fold(i))
        .collect()
}

/// The track `offset` rows below (above when negative) track `t`.
pub fn track_below(p: &Project, t: usize, offset: i32) -> Option<usize> {
    let rows = visible_tracks(p);
    let at = rows.iter().position(|&i| i == t)?;
    rows.get(at.checked_add_signed(offset as isize)?).copied()
}

/// Whether every dragged region can go `offset` rows down: there is a track there for each and
/// it can hold it.
pub fn offset_fits(p: &Project, group: &[(usize, usize, f64)], offset: i32) -> bool {
    !group.is_empty()
        && group.iter().all(|&(t, r, _)| {
            let region = p.tracks.get(t).and_then(|x| x.regions.get(r));
            match (region, track_below(p, t, offset)) {
                (Some(region), Some(to)) => fits(p.tracks[to].kind, region),
                _ => false,
            }
        })
}

/// Moves the regions `picked` `offset` rows down and selects them. Returns where each went, in
/// the order given. The caller has checked [`offset_fits`].
pub(super) fn move_across(
    p: &mut Project,
    v: &mut TracksView,
    picked: &[(usize, usize)],
    offset: i32,
) -> Vec<(usize, usize)> {
    let targets: Vec<usize> = picked
        .iter()
        .map(|&(t, _)| track_below(p, t, offset).unwrap_or(t))
        .collect();
    // Take them out highest index first, so the others keep theirs until their turn.
    let mut order: Vec<usize> = (0..picked.len()).collect();
    order.sort_unstable_by_key(|&i| std::cmp::Reverse(picked[i]));
    let mut taken: Vec<(usize, Region)> = order
        .iter()
        .map(|&i| {
            let (t, r) = picked[i];
            (i, p.tracks[t].regions.remove(r))
        })
        .collect();
    taken.reverse();
    let mut landed = vec![(0, 0); picked.len()];
    for (i, region) in taken {
        let to = targets[i];
        p.tracks[to].regions.push(region);
        landed[i] = (to, p.tracks[to].regions.len() - 1);
    }
    let primary = v.selected;
    v.select_many(&landed);
    if let Some(i) = picked.iter().position(|&x| Some(x) == primary) {
        v.make_primary(landed[i].0, landed[i].1);
    }
    if let Some(&(t, _)) = landed.first() {
        p.selected_track = t;
    }
    p.song_rev += 1;
    landed
}

// ------------------------------------------------------------------ track headers

/// A dragged track header is dropped at `place`. Not while recording: what is being recorded
/// is found by its track's number.
pub fn drop_header(
    p: &mut Project,
    s: &mut ViewState,
    from: usize,
    place: crate::model::Place,
) -> bool {
    if s.rec.target().is_some() || s.audio_rec.regions().next().is_some() {
        return false;
    }
    let moved = p.move_track(from, place).is_some();
    if moved {
        forget_track_indexes(s);
        s.tracks.tools.renaming = None;
    }
    moved
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests;
