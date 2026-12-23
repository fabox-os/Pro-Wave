//! Flex Time and Flex Pitch as a region keeps them: the warp markers and note shapes, and the
//! edits made to them.
use crate::i18n::tr;
use crate::model::{AudioRegion, Project};
use crate::waker::Waker;
use prowave_engine::{AudioFile, FlexMode, FlexParams, NoteShape, PitchShift, TempoMap, WarpPoint};

/// The Flex edit of an audio region.
#[derive(Clone, Debug)]
pub struct FlexEdit {
    pub mode: FlexMode,
    /// Flex markers: `src` seconds into the recording plays at `dst` seconds from the start of
    /// the region.
    pub markers: Vec<WarpPoint>,
    /// Flex Pitch: stretches of the result (seconds from the region's start) moved in pitch.
    pub pitch: Vec<PitchShift>,
    /// Flex Pitch keeps the formants of a voice where they were, so a voice moved up does not
    /// sound smaller (for voices: on a plain tone a big move down sounds worse with it).
    pub keep_formants: bool,
    /// The settings of the Flex mode.
    pub params: FlexParams,
    /// Flex Pitch's drift, vibrato, formant and gain of single notes (result time).
    pub shapes: Vec<NoteShape>,
    /// The transients of the recording (seconds into it) as edited by hand; none: found by
    /// their `sensitivity`.
    pub transients: Option<Vec<f64>>,
    /// How many transients are found, 0 to 1.
    pub sensitivity: f32,
    /// The markers were made by following the Groove Track, for this (see `groove_follow`).
    pub groove: Option<u64>,
    /// The markers the times of `pitch` and `shapes` were last placed with.
    pub placed_with: Vec<WarpPoint>,
    /// The recording the edit starts from (the region's `file` is the result).
    pub original: AudioFile,
    /// The [`FlexEdit::fingerprint`] the region's `file` was made for (0: not made yet).
    pub rendered: u64,
}

impl FlexEdit {
    pub fn new(original: AudioFile, mode: FlexMode) -> Self {
        Self {
            mode,
            markers: Vec::new(),
            pitch: Vec::new(),
            keep_formants: false,
            params: FlexParams::default(),
            shapes: Vec::new(),
            transients: None,
            sensitivity: 0.5,
            groove: None,
            placed_with: Vec::new(),
            original,
            rendered: 0,
        }
    }

    /// A number that changes with anything that changes the sound.
    pub fn fingerprint(&self) -> u64 {
        let mut h = 0xcbf2_9ce4_8422_2325u64;
        let mut mix = |w: u64| h = (h ^ w).wrapping_mul(0x0000_0100_0000_01b3);
        for b in self.original.path.to_string_lossy().bytes() {
            mix(u64::from(b));
        }
        // The recording itself: a file that was replaced under the same name is another sound.
        mix(self.original.frames);
        mix(u64::from(self.original.sample_rate));
        mix(self.original.channels as u64);
        mix(std::fs::metadata(&self.original.path)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_secs()));
        for b in self.mode.name().bytes() {
            mix(u64::from(b));
        }
        for m in &self.markers {
            mix(m.src.to_bits());
            mix(m.dst.to_bits());
        }
        mix(0xfeed);
        for p in &self.pitch {
            mix(p.start.to_bits());
            mix(p.end.to_bits());
            mix(u64::from(p.semitones.to_bits()));
        }
        mix(u64::from(self.keep_formants));
        if !self.shapes.iter().all(NoteShape::is_plain) {
            for n in &self.shapes {
                mix(n.start.to_bits());
                mix(n.end.to_bits());
                for x in [
                    n.drift,
                    n.drift_in,
                    n.drift_out,
                    n.vibrato,
                    n.formant,
                    n.gain_db,
                ] {
                    mix(u64::from(x.to_bits()));
                }
            }
        }
        if self.params != FlexParams::default() {
            let p = self.params;
            for x in [
                p.decay,
                p.slice_length,
                p.loop_length,
                p.loop_offset,
                p.grain,
                p.grain_crossfade,
            ] {
                mix(u64::from(x.to_bits()));
            }
            mix(u64::from(p.fill_gaps) * 2 + u64::from(p.percussive));
        }
        if prowave_engine::uses_transients(self.mode, self.params) {
            mix(u64::from(self.sensitivity.to_bits()));
            for t in self.transients.iter().flatten() {
                mix(t.to_bits());
            }
        }
        h.max(1)
    }

    /// The length of the sound the edit makes, in seconds: the rendered result has this length.
    /// The region's end and the Flex markers on screen are both placed by it.
    pub fn length(&self) -> f64 {
        let duration = self.original.duration_secs().max(0.0);
        match self.markers.last() {
            Some(m) => m.dst + (duration - m.src).max(0.0),
            None => duration,
        }
    }

    /// Nothing is moved: the region plays the recording itself.
    pub fn is_neutral(&self) -> bool {
        self.markers.is_empty()
            && self.pitch.is_empty()
            && self.shapes.iter().all(NoteShape::is_plain)
            && !self.params.changes_sound(self.mode)
    }

    /// Keeps the pitch moves and note shapes on their notes after the markers changed.
    pub fn follow_markers(&mut self) {
        if self.placed_with == self.markers {
            return;
        }
        let before = std::mem::replace(&mut self.placed_with, self.markers.clone());
        let moved = self.clone();
        let place = |t: f64| moved.place_of(source_at(&before, t));
        for p in &mut self.pitch {
            (p.start, p.end) = (place(p.start), place(p.end));
        }
        for n in &mut self.shapes {
            (n.start, n.end) = (place(n.start), place(n.end));
        }
    }

    /// Where moment `src` of the recording plays, in seconds from the region's start.
    pub fn place_of(&self, src: f64) -> f64 {
        let mut prev = WarpPoint { src: 0.0, dst: 0.0 };
        for m in &self.markers {
            if src < m.src {
                let span = m.src - prev.src;
                return if span > 0.0 {
                    prev.dst + (src - prev.src) * (m.dst - prev.dst) / span
                } else {
                    m.dst
                };
            }
            prev = *m;
        }
        prev.dst + (src - prev.src)
    }
}

pub fn audio_of(p: &Project, t: usize, r: usize) -> Option<&AudioRegion> {
    p.tracks.get(t)?.regions.get(r)?.audio.as_ref()
}

/// The recording under region `r`: the original of its Flex edit, or its file.
pub fn recording_of(a: &AudioRegion) -> &AudioFile {
    a.flex.as_ref().map_or(&a.file, |f| &f.original)
}

/// The source path used to identify the recording across Flex renders.
pub fn recording_path(a: &AudioRegion) -> &std::path::Path {
    &recording_of(a).path
}

/// The name of a Flex mode, translated.
pub fn mode_label(mode: FlexMode) -> &'static str {
    match mode {
        FlexMode::Slicing => tr("Slicing"),
        FlexMode::Rhythmic => tr("Rhythmic"),
        FlexMode::Monophonic => tr("Monophonic"),
        FlexMode::Polyphonic => tr("Polyphonic"),
        FlexMode::Speed => tr("Speed"),
        FlexMode::Tempophone => tr("Tempophone"),
    }
}

/// The stretch of its (made) file that a region with a Flex edit shows: where it starts and
/// how long it is, in seconds.
pub fn shown_span(a: &AudioRegion) -> (f64, f64) {
    let sr = f64::from(a.file.sample_rate.max(1));
    if a.plays_part() {
        let (start, len) = a.part();
        (start as f64 / sr, (len as f64 / sr).max(1e-3))
    } else {
        let length = a
            .flex
            .as_ref()
            .map_or(a.file.duration_secs(), FlexEdit::length);
        (0.0, length.max(1e-3))
    }
}

/// Where the first frame of region `(t, r)`'s file is in the song, in beats: the region's
/// start, or before it for a region that starts further into its file.
pub fn file_origin(p: &Project, t: usize, r: usize) -> f64 {
    let start = p.region_start_beats(&p.tracks[t].regions[r]);
    match audio_of(p, t, r) {
        Some(a) if a.start_frame > 0 => {
            let into = a.start_frame as f64 / f64::from(a.file.sample_rate.max(1));
            let map = p.tempo_map();
            map.beat_at(map.seconds_at(start) - into)
        }
        _ => start,
    }
}

/// Sets the Flex mode of an audio region (turning Flex on for it).
pub fn set_mode(p: &mut Project, t: usize, r: usize, mode: FlexMode) {
    let Some(a) = p
        .tracks
        .get_mut(t)
        .and_then(|t| t.regions.get_mut(r))
        .and_then(|r| r.audio.as_mut())
    else {
        return;
    };
    // The edit is made from the whole recording; a region that was trimmed or split plays
    // its own part of the result.
    // Flex edits the sound the region has now: it stops following the project.
    a.follow = None;
    match &mut a.flex {
        Some(f) => f.mode = mode,
        None => a.flex = Some(FlexEdit::new(a.file.clone(), mode)),
    }
}

/// Turns Flex Pitch's formant keeping on or off for a region with a Flex edit.
pub fn toggle_keep_formants(p: &mut Project, t: usize, r: usize) {
    if let Some(f) = p
        .tracks
        .get_mut(t)
        .and_then(|t| t.regions.get_mut(r))
        .and_then(|r| r.audio.as_mut())
        .and_then(|a| a.flex.as_mut())
    {
        f.keep_formants = !f.keep_formants;
    }
}

/// Removes the Flex edits of a region: it plays its recording again.
pub fn remove(p: &mut Project, t: usize, r: usize, waker: &Waker) {
    let Some(a) = p
        .tracks
        .get_mut(t)
        .and_then(|t| t.regions.get_mut(r))
        .and_then(|r| r.audio.as_mut())
    else {
        return;
    };
    if let Some(f) = a.flex.take() {
        *a = crate::import::audio_region(f.original, waker);
        p.song_rev += 1;
    }
}

/// Flex markers that put the moments `src` of the recording at `dst`, kept in order (a
/// marker that would go back in time, or land on another, is left out).
pub fn markers_from(pairs: impl IntoIterator<Item = (f64, f64)>) -> Vec<WarpPoint> {
    let mut out: Vec<WarpPoint> = Vec::new();
    for (src, dst) in pairs {
        if !(src.is_finite() && dst.is_finite() && src > 0.0 && dst > 0.0) {
            continue;
        }
        if out
            .last()
            .is_some_and(|m| src <= m.src + 0.002 || dst <= m.dst + 0.002)
        {
            continue;
        }
        out.push(WarpPoint { src, dst });
    }
    out
}

/// The marker nearest `dst` (seconds of the result) within `tol` seconds, for a click at
/// `dst` (Logic: the Flex marker under the pointer).
pub fn marker_near(markers: &[WarpPoint], dst: f64, tol: f64) -> Option<usize> {
    if !(dst.is_finite() && tol.is_finite() && tol >= 0.0) {
        return None;
    }
    markers
        .iter()
        .enumerate()
        .map(|(i, m)| (i, (m.dst - dst).abs()))
        .filter(|(_, d)| *d <= tol)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(i, _)| i)
}

/// Moves marker `i` to `dst` seconds of the result. It stays after the marker before it and
/// before the one after it, so the markers keep their order.
pub fn move_marker(markers: &mut [WarpPoint], i: usize, dst: f64) {
    /// The least distance between two markers, in seconds.
    const GAP: f64 = 0.002;
    if !dst.is_finite() || i >= markers.len() {
        return;
    }
    let low = match i.checked_sub(1).and_then(|k| markers.get(k)) {
        Some(m) => m.dst + GAP,
        None => 0.0,
    };
    let high = markers.get(i + 1).map_or(f64::INFINITY, |m| m.dst - GAP);
    if high > low {
        markers[i].dst = dst.clamp(low, high);
    }
}

/// Adds a marker: moment `src` of the recording plays at moment `dst` of the result. Returns
/// its index. Nothing is added for a value that is not finite, that lands on another marker,
/// or that would put the markers out of order.
pub fn add_marker(markers: &mut Vec<WarpPoint>, src: f64, dst: f64) -> Option<usize> {
    const GAP: f64 = 0.002;
    if !(src.is_finite() && dst.is_finite() && src > 0.0 && dst > 0.0) {
        return None;
    }
    let at = markers
        .iter()
        .position(|m| m.src > src)
        .unwrap_or(markers.len());
    if at > 0 {
        let before = &markers[at - 1];
        if src <= before.src + GAP || dst <= before.dst + GAP {
            return None;
        }
    }
    if let Some(after) = markers.get(at) {
        if src >= after.src - GAP || dst >= after.dst - GAP {
            return None;
        }
    }
    markers.insert(at, WarpPoint { src, dst });
    Some(at)
}

/// Removes marker `i`. False when there is no such marker.
pub fn remove_marker(markers: &mut Vec<WarpPoint>, i: usize) -> bool {
    if i < markers.len() {
        markers.remove(i);
        true
    } else {
        false
    }
}

/// Where moment `dst` of the result is in the recording: the inverse of
/// [`FlexEdit::place_of`].
pub fn source_at(markers: &[WarpPoint], dst: f64) -> f64 {
    let mut prev = WarpPoint { src: 0.0, dst: 0.0 };
    for m in markers {
        if dst < m.dst {
            let span = m.dst - prev.dst;
            return if span > 0.0 {
                prev.src + (dst - prev.dst) * (m.src - prev.src) / span
            } else {
                m.src
            };
        }
        prev = *m;
    }
    prev.src + (dst - prev.dst)
}

/// The markers that make the beats `beats` (seconds into the recording) land on the project's
/// beats, from the beat nearest the first one on. Also the result's length.
pub fn follow_tempo(
    beats: &[f64],
    duration: f64,
    map: &TempoMap,
    origin: f64,
) -> (Vec<WarpPoint>, f64) {
    let Some(first) = beats.first() else {
        return (Vec::new(), duration);
    };
    let s0 = map.seconds_at(origin);
    let k0 = (map.beat_at(s0 + first) - origin).round().max(0.0);
    let markers = markers_from(
        beats
            .iter()
            .enumerate()
            .map(|(k, b)| (*b, map.seconds_at(origin + k0 + k as f64) - s0)),
    );
    let length = match markers.last() {
        Some(m) => m.dst + (duration - m.src).max(0.0),
        None => duration,
    };
    (markers, length)
}

/// Flex markers that put `beats` (seconds into the recording, as the Smart Tempo Editor has
/// them) on the project's beats, set on region `r` of track `t` at once.
pub fn follow_beats(p: &mut Project, t: usize, r: usize, beats: &[f64]) {
    let Some(a) = audio_of(p, t, r) else { return };
    let duration = recording_of(a).duration_secs();
    let origin = file_origin(p, t, r);
    let map = p.tempo_map();
    // The editor's beats are of the file the region plays; with an edit already there they are
    // taken back to the recording.
    let edit = a.flex.clone();
    let src: Vec<f64> = match &edit {
        Some(e) if !e.markers.is_empty() => {
            beats.iter().map(|b| source_at(&e.markers, *b)).collect()
        }
        _ => beats.to_vec(),
    };
    let (markers, length) = follow_tempo(&src, duration, &map, origin);
    let mode = flex_mode_of(p, t, r);
    set_mode(p, t, r, mode);
    if let Some(f) = p.tracks[t].regions[r]
        .audio
        .as_mut()
        .and_then(|a| a.flex.as_mut())
    {
        f.markers = markers;
    }
    cover(p, t, r, length);
    p.song_rev += 1;
}

/// The nearest MIDI note to `pitch` that is in the key with `fifths` sharps or flats.
pub fn nearest_in_key(pitch: f32, fifths: i8) -> f32 {
    const NATURAL: [i32; 7] = [0, 2, 4, 5, 7, 9, 11];
    let alt = crate::score::alterations(fifths);
    let pcs: Vec<i32> = (0..7)
        .map(|l| (NATURAL[l] + i32::from(alt[l])).rem_euclid(12))
        .collect();
    let base = pitch.round() as i32;
    (-6..=6)
        .map(|d| base + d)
        .filter(|m| pcs.contains(&m.rem_euclid(12)))
        .min_by(|a, b| {
            (*a as f32 - pitch)
                .abs()
                .total_cmp(&(*b as f32 - pitch).abs())
        })
        .unwrap_or(base) as f32
}

/// Makes region `r` of track `t` cover the whole result of its Flex edit, `length` seconds
/// long. A region that was trimmed keeps its borders.
pub fn cover(p: &mut Project, t: usize, r: usize, length: f64) {
    if audio_of(p, t, r).is_none_or(AudioRegion::plays_part) {
        return;
    }
    let origin = p.region_start_beats(&p.tracks[t].regions[r]);
    let map = p.tempo_map();
    let end = p.beats_to_bar(map.beat_at(map.seconds_at(origin) + length));
    let region = &mut p.tracks[t].regions[r];
    region.len_bars = (end as f32 - (region.start_bar - 1.0)).max(1.0 / 64.0);
}

/// The region's Flex mode, or the one that suits its track (Monophonic for most recordings).
pub fn flex_mode_of(p: &Project, t: usize, r: usize) -> FlexMode {
    let track = p.tracks.get(t).and_then(|t| t.params.flex_mode);
    audio_of(p, t, r)
        .and_then(|a| a.flex.as_ref())
        .map(|f| f.mode)
        .or(track)
        .unwrap_or(FlexMode::Monophonic)
}
