//! What a finished audio recording becomes on its track.
use super::*;

/// Turns the red region into the finished audio region: its length is the file's.
pub(super) fn apply_take(
    p: &mut Project,
    t: usize,
    r: usize,
    start: f64,
    file: AudioFile,
    latency_frames: u64,
    waker: &Waker,
) {
    // The take sounds late by the delay of the output and the input, so the region starts that
    // far into the file.
    let skip = latency_skip(&file, latency_frames);
    let kept = (file.frames - skip) as f64 / f64::from(file.sample_rate.max(1));
    let end = p.tempo_map().advance(start, kept);
    let len_bars = (p.beats_to_bar(end) - p.beats_to_bar(start)) as f32;
    let name = p.tracks[t].name.clone();
    let region = &mut p.tracks[t].regions[r];
    region.name = name;
    region.len_bars = len_bars;
    let mut audio = crate::import::audio_region(file, waker);
    audio.start_frame = skip;
    region.audio = Some(audio);
    p.song_rev += 1;
}

/// Turns a recording made over more than one pass of the cycle into a take folder covering
/// the cycle (with Autopunch, the punched part of it), one take per pass; the region plays the
/// last. `false` when the cycle never came round (the region is left for [`apply_take`]).
pub(super) fn cycle_takes(
    p: &mut Project,
    take: &Take,
    file: &AudioFile,
    latency_frames: u64,
) -> Result<bool, String> {
    let Some((from, to)) = take.cycle else {
        return Ok(false);
    };
    let (start, end) = match take.punch {
        Some((a, b)) if b.min(to) > a.max(from) => (a.max(from), b.min(to)),
        _ => (from, to),
    };
    let tempo = p.tempo_map();
    let secs = |beat: f64| tempo.seconds_at(beat);
    let times = crate::audio_takes::Times {
        from_cycle_start: secs(take.start) - secs(from),
        first_pass: secs(to) - secs(take.start),
        cycle: secs(to) - secs(from),
        window: (secs(start) - secs(from), secs(end) - secs(from)),
    };
    let skip = latency_skip(file, latency_frames);
    let dir = take.path.parent().unwrap_or(std::path::Path::new("."));
    let name = p.tracks[take.track].name.clone();
    let stem = take
        .path
        .file_stem()
        .map_or_else(|| name.clone(), |s| s.to_string_lossy().into_owned());
    let Some(files) = crate::audio_takes::split_passes(file, skip, times, dir, &stem)? else {
        return Ok(false);
    };
    if files.is_empty() {
        return Ok(false);
    }
    let start_bar = p.beats_to_bar(start) as f32;
    let len_bars = p.beats_to_bar(end) as f32 - start_bar;
    let region = &mut p.tracks[take.track].regions[take.region];
    region.name = name;
    region.place_recorded(start_bar + 1.0);
    region.len_bars = len_bars;
    let mut folder = crate::audio_takes::folder(files, (end - start) as f32);
    region.audio = folder.takes.last().and_then(|t| t.audio.clone());
    // One pass reached the punch range: an ordinary region.
    if folder.takes.len() > 1 {
        folder.open = false;
        region.folder = Some(folder);
    }
    p.song_rev += 1;
    Ok(true)
}

/// The frames at the start of a recording that are the devices' delay. None are skipped when
/// the delay is longer than half the file: a short take, or a wrong delay, then costs some
/// alignment instead of the whole recording.
pub(super) fn latency_skip(file: &AudioFile, latency_frames: u64) -> u64 {
    if file.frames > latency_frames * 2 {
        latency_frames
    } else {
        0
    }
}

/// Autopunch without a cycle: the region keeps what was recorded between punch in and out.
/// `false` when the recording stopped before punch in (nothing is left of it).
pub(super) fn apply_punch(
    p: &mut Project,
    take: &Take,
    file: AudioFile,
    latency_frames: u64,
    (punch_in, punch_out): (f64, f64),
    waker: &Waker,
) -> bool {
    let tempo = p.tempo_map();
    let rate = f64::from(file.sample_rate.max(1));
    let skip = latency_skip(&file, latency_frames);
    let from = punch_in.max(take.start);
    let lead = ((tempo.seconds_at(from) - tempo.seconds_at(take.start)).max(0.0) * rate).round();
    let first = skip + lead as u64;
    let recorded = file.frames.saturating_sub(first);
    let span = ((tempo.seconds_at(punch_out) - tempo.seconds_at(from)).max(0.0) * rate).round();
    let len = recorded.min(span as u64);
    if len == 0 {
        return false;
    }
    let end = tempo.advance(from, len as f64 / rate);
    let start_bar = p.beats_to_bar(from) as f32;
    let len_bars = p.beats_to_bar(end) as f32 - start_bar;
    let name = p.tracks[take.track].name.clone();
    let region = &mut p.tracks[take.track].regions[take.region];
    region.name = name;
    region.place_recorded(start_bar + 1.0);
    region.len_bars = len_bars;
    let mut audio = crate::import::audio_region(file, waker);
    audio.start_frame = first;
    audio.len_frames = Some(len);
    region.audio = Some(audio);
    p.song_rev += 1;
    true
}
