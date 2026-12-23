//! The Audio Track Editor's waveform: a bar ruler, the trim edges, transient markers and Flex
//! markers. Times here are seconds into the file the region plays (the made sound of a Flex
//! edit).
use crate::flex_edit;
use crate::flex_edit::FlexEdit;
pub use crate::model::Project;
/// The shortest region a trim leaves, in seconds.
pub const MIN_LENGTH: f64 = 0.02;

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
