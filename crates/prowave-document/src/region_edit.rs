//! Splitting, joining and fitting regions.
use crate::model::{AudioRegion, Control, Generated, Note, Project, Region, TakeFolder, TrackKind};

/// The regions the clipboard holds (Edit > Copy / Cut), earliest first.
pub type RegionClip = Vec<Region>;

/// A MIDI region with its own notes: the only kind that can be quantized.
pub fn plain_midi(r: &Region) -> bool {
    r.audio.is_none() && r.folder.is_none() && r.generated.is_none()
}

/// Whether a track of kind `kind` can hold `r`: audio regions go on audio tracks, the others on
/// tracks that play MIDI; a sung region only on an Aria track (which also takes regions of
/// notes).
pub fn fits(kind: TrackKind, r: &Region) -> bool {
    kind.has_regions()
        && if kind == TrackKind::Aria {
            // Notes are sung here, with or without words yet; a sung region's sound is made
            // again from them.
            r.audio.is_none() || r.aria.is_some()
        } else if r.aria.is_some() {
            false
        } else {
            r.audio.is_some() == (kind == TrackKind::Audio)
        }
}

/// Whether the clipboard regions fit the selected track.
pub fn can_paste(p: &Project, clip: &RegionClip) -> bool {
    let Some(track) = p.tracks.get(p.selected_track) else {
        return false;
    };
    !clip.is_empty() && clip.iter().all(|r| fits(track.kind, r))
}

/// Smallest piece (in quarter notes) a split may leave on either side.
pub const MIN_PIECE: f64 = 1e-6;

/// How far apart (in quarter notes) the edges of two regions may be and still touch. Bars are
/// stored as `f32`, so two edges that meet are not exactly equal.
pub const TOUCH: f64 = 1e-3;

/// Whether a region can be cut and joined: all but a Flex Time or Flex Pitch audio region.
pub fn editable(r: &Region) -> bool {
    // A folder of audio takes is flattened before it is cut.
    r.audio.as_ref().is_none_or(|a| a.flex.is_none())
        && !r.folder.as_ref().is_some_and(crate::audio_takes::has_audio)
}

/// Cuts MIDI notes and controllers `at` beats into two pieces. The left piece keeps what starts
/// before the cut (a note that crosses it ends there). The right one keeps what starts at or
/// after it, moved to its own start. Returns the left notes and controls, then the right ones.
pub fn cut_notes(
    notes: &[Note],
    controls: &[Control],
    at: f32,
) -> (Vec<Note>, Vec<Control>, Vec<Note>, Vec<Control>) {
    let left_notes = notes
        .iter()
        .filter(|n| n.start < at)
        .map(|n| Note {
            len: n.len.min(at - n.start),
            ..*n
        })
        .collect();
    let right_notes = notes
        .iter()
        .filter(|n| n.start >= at)
        .map(|n| Note {
            start: n.start - at,
            ..*n
        })
        .collect();
    let left_controls = controls.iter().filter(|c| c.start < at).copied().collect();
    let right_controls = controls
        .iter()
        .filter(|c| c.start >= at)
        .map(|c| Control {
            start: c.start - at,
            ..*c
        })
        .collect();
    (left_notes, left_controls, right_notes, right_controls)
}

/// How many frames of an audio region's part play before the beat `at`. The sound runs in real
/// time, so the frames follow the tempo map. `None` when either side of the cut would have no
/// frames.
pub fn cut_frames(p: &Project, region: &Region, a: &AudioRegion, at: f64) -> Option<u64> {
    let map = p.tempo_map();
    let secs = map.seconds_at(at) - map.seconds_at(p.region_start_beats(region));
    let before = (secs * f64::from(a.file.sample_rate)).round();
    let (_, len) = a.part();
    ((1.0..=(len as f64 - 1.0)).contains(&before)).then_some(before as u64)
}

/// Whether the playhead is inside region `r` of track `t`, away from its edges, and the region
/// can be cut there.
pub fn can_split_at(p: &Project, t: usize, r: usize) -> bool {
    can_split_at_beat(p, t, r, p.position_beats)
}

/// Whether beat `at` is inside region `r` of track `t`, away from its edges, and the region can
/// be cut there.
pub fn can_split_at_beat(p: &Project, t: usize, r: usize, at: f64) -> bool {
    let Some(region) = p.tracks.get(t).and_then(|tr| tr.regions.get(r)) else {
        return false;
    };
    editable(region)
        && at > p.region_start_beats(region) + MIN_PIECE
        && at < p.region_end_beats(region) - MIN_PIECE
        && region
            .audio
            .as_ref()
            .is_none_or(|a| cut_frames(p, region, a, at).is_some())
}

/// Cuts region `r` of track `t` in two at beat `at`. The left piece stays at `r`; the right one
/// (appended to the track) plays on from the cut. Returns the right piece's index, or `None`
/// when the cut would leave an audio piece with no frames (nothing is changed then).
pub fn split_region(p: &mut Project, t: usize, r: usize, at: f64) -> Option<usize> {
    let region = p.tracks.get(t)?.regions.get(r)?.clone();
    let local = (at - p.region_start_beats(&region)) as f32;
    let cut_bar = p.beats_to_bar(at) as f32 + 1.0;
    let end_bar = region.start_bar + region.len_bars;
    let mut left = region.clone();
    let mut right = region.clone();
    left.len_bars = cut_bar - region.start_bar;
    right.start_bar = cut_bar;
    right.len_bars = end_bar - cut_bar;
    (left.auto, right.auto) = region.auto.split(f64::from(local));

    if let Some(folder) = &region.folder {
        let (lf, rf) = folder.split(local);
        lf.apply(&mut left.notes, &mut left.controls);
        rf.apply(&mut right.notes, &mut right.controls);
        left.folder = Some(lf);
        right.folder = Some(rf);
    } else {
        let (ln, lc, rn, rc) = cut_notes(&region.notes, &region.controls, local);
        left.notes = ln;
        left.controls = lc;
        right.notes = rn;
        right.controls = rc;
    }

    if let Some(a) = &region.audio {
        let before = cut_frames(p, &region, a, at)?;
        let (start, total) = a.part();
        // A forward region plays its part from the start of it; a reversed one from its end, so
        // its left piece holds the later frames of the file and its right piece the earlier.
        let (left_start, right_start) = if region.params.reverse {
            (start + total - before, start)
        } else {
            (start, start + before)
        };
        left.audio = Some(AudioRegion {
            start_frame: left_start,
            len_frames: Some(before),
            ..a.clone()
        });
        right.audio = Some(AudioRegion {
            start_frame: right_start,
            len_frames: Some(total - before),
            ..a.clone()
        });
        // The cut is not faded: the left piece keeps the fade in and the right one the fade out.
        left.params.fade_out = 0.0;
        right.params.fade_in = 0.0;
    }

    // A generated piece keeps its settings. Its notes are the cut ones, so they are marked as
    // made for the piece's own bars: making them again would start the settings over here.
    if left.generated.is_some() {
        let key = p.generated_key(&left);
        if let Some(g) = left.generated.as_mut() {
            g.made_for = key;
        }
    }
    if right.generated.is_some() {
        let key = p.generated_key(&right);
        if let Some(g) = right.generated.as_mut() {
            g.made_for = key;
        }
    }

    let track = &mut p.tracks[t];
    track.regions[r] = left;
    track.regions.push(right);
    Some(track.regions.len() - 1)
}

/// Whether two regions' edges meet on the timeline: `b` starts where `a` ends.
pub fn touches(p: &Project, a: &Region, b: &Region) -> bool {
    (p.region_end_beats(a) - p.region_start_beats(b)).abs() < TOUCH
}

/// The number of takes of a take folder region.
pub fn takes_of(r: &Region) -> Option<usize> {
    r.folder.as_ref().map(|f| f.takes.len())
}

/// Whether audio region `b` plays on from where `a` stops: the same file with the same edits
/// (the fades aside), next to `a` on the timeline, and on the next frames of the file. A
/// reversed pair runs the other way through the file, so `b` then holds the frames before `a`'s.
pub fn audio_follows(p: &Project, a: &Region, b: &Region) -> bool {
    let (Some(x), Some(y)) = (a.audio.as_ref(), b.audio.as_ref()) else {
        return false;
    };
    let (mut ea, mut eb) = (a.params, b.params);
    (ea.fade_in, ea.fade_out, eb.fade_in, eb.fade_out) = (0.0, 0.0, 0.0, 0.0);
    let (xs, xl) = x.part();
    let (ys, yl) = y.part();
    let frames_follow = if a.params.reverse {
        ys + yl == xs
    } else {
        xs + xl == ys
    };
    x.file.path == y.file.path && ea == eb && touches(p, a, b) && frames_follow
}

/// Whether the regions (earliest first) join into one: all MIDI regions (plain or made from
/// settings), all audio regions that play on from one another, or all take folders with the same
/// number of takes that touch. Flex edited audio never joins.
pub fn joinable(p: &Project, pieces: &[&Region]) -> bool {
    let Some(first) = pieces.first() else {
        return false;
    };
    if !pieces.iter().all(|r| editable(r)) {
        return false;
    }
    if first.audio.is_some() {
        pieces.windows(2).all(|w| audio_follows(p, w[0], w[1]))
    } else if first.folder.is_some() {
        pieces.iter().all(|r| r.folder.is_some())
            && pieces
                .windows(2)
                .all(|w| touches(p, w[0], w[1]) && takes_of(w[0]) == takes_of(w[1]))
    } else {
        pieces
            .iter()
            .all(|r| r.audio.is_none() && r.folder.is_none())
    }
}

/// The settings a joined MIDI region keeps. When every piece is made from the same settings and
/// they play on one after another, the joined region keeps them too, and its notes (the pieces'
/// own) are not made again. Otherwise it has none, and its notes are plain.
pub fn joined_settings(p: &Project, pieces: &[&Region], joined: &Region) -> Option<Generated> {
    let first = pieces.first()?.generated.as_ref()?;
    let same = pieces.iter().all(|r| {
        r.generated
            .as_ref()
            .is_some_and(|g| g.source == first.source)
    });
    let next = pieces.windows(2).all(|w| touches(p, w[0], w[1]));
    (same && next).then(|| {
        let mut g = Generated::new(first.source.clone());
        g.made_for = p.generated_key(joined);
        g
    })
}

/// The region that joins the regions `rs` (indexes on track `t`, earliest first). It takes the
/// earliest region's name and settings, with the notes, audio or takes of all of them. `None`
/// when the regions cannot be joined.
pub fn join_pieces(p: &Project, t: usize, rs: &[usize]) -> Option<Region> {
    let regions = &p.tracks.get(t)?.regions;
    let pieces: Vec<&Region> = rs.iter().map(|&r| regions.get(r)).collect::<Option<_>>()?;
    let first = *pieces.first()?;
    let base = p.region_start_beats(first);
    let end = pieces
        .iter()
        .map(|r| p.region_end_beats(r))
        .fold(f64::MIN, f64::max);
    let mut joined = first.clone();
    joined.start_bar = p.beats_to_bar(base) as f32 + 1.0;
    joined.len_bars = (p.beats_to_bar(end) - p.beats_to_bar(base)) as f32;
    for r in pieces.iter().skip(1) {
        let offset = p.region_start_beats(r) - base;
        joined.auto.join(&r.auto, offset);
    }

    if let Some(a) = &first.audio {
        // The joined region plays from the earliest frame of the pieces to the latest.
        let (start, stop) = pieces
            .iter()
            .filter_map(|r| r.audio.as_ref())
            .map(|x| {
                let (s, l) = x.part();
                (s, s + l)
            })
            .fold((u64::MAX, 0), |(lo, hi), (s, e)| (lo.min(s), hi.max(e)));
        let frames = a.file.frames;
        joined.audio = Some(AudioRegion {
            start_frame: start,
            // The whole file is kept as it is when no part of it is cut off, as an unsplit
            // region keeps it.
            len_frames: (start != 0 || stop != frames).then_some(stop - start),
            ..a.clone()
        });
        // The fade in is the first piece's, the fade out the last one's (the cuts are not faded).
        joined.params.fade_out = pieces.last()?.params.fade_out;
    } else if let Some(folder) = &first.folder {
        let mut joined_folder = folder.clone();
        for r in pieces.iter().skip(1) {
            joined_folder = TakeFolder::joined(&joined_folder, r.folder.as_ref()?)?;
        }
        joined_folder.apply(&mut joined.notes, &mut joined.controls);
        joined.folder = Some(joined_folder);
    } else {
        joined.notes.clear();
        joined.controls.clear();
        for r in &pieces {
            // Each region's notes move on by how far it starts after the first one.
            let off = (p.region_start_beats(r) - base) as f32;
            joined.notes.extend(r.notes.iter().map(|n| Note {
                start: n.start + off,
                ..*n
            }));
            joined.controls.extend(r.controls.iter().map(|c| Control {
                start: c.start + off,
                ..*c
            }));
        }
        joined.generated = joined_settings(p, &pieces, &joined);
    }
    Some(joined)
}

/// Grid used by Functions > Quantize when the region's Quantize setting is Off: 1/16 note.
pub const DEFAULT_QUANTIZE_GRID: f32 = 0.25;
