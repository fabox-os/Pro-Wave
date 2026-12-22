//! What ties an audio region to the Apple Loop it plays, so that it keeps following the
//! project's tempo and key for as long as it is in the song (Logic: Apple Loops follow the
//! project). The region plays a copy of the loop made for where it is; the loop itself is
//! what the project saves, and the copy is made again from it.
use super::adapt::{Change, LoopKey, MAX_SEMITONES, RATIO_RANGE};
use crate::apple_loops::LoopTags;
use crate::model::{AudioRegion, Project, TempoPoint};
use prowave_engine::{AudioFile, TempoMap, MAX_FLEX_POINTS};
use std::hash::{Hash, Hasher};
use std::sync::Arc;

/// The most beats a loop may say it has.
const MAX_BEATS: f64 = 100_000.0;

/// A part of a file: the first frame and how many (`None`: to the end).
type Part = (u64, Option<u64>);

/// The tempo and key of a project, as the work on a loop needs them.
pub struct Timeline {
    pub map: TempoMap,
    points: Vec<TempoPoint>,
    pub key: &'static str,
}

impl Timeline {
    pub fn of(p: &Project) -> Self {
        Self {
            map: p.tempo_map(),
            points: p.tempo_points(),
            key: p.key,
        }
    }

    /// The beats from `from` to `to` where the tempo map has to be sampled: both ends, each
    /// tempo change between them, and every beat of a tempo curve.
    fn marks(&self, from: f64, to: f64) -> Vec<f64> {
        let mut marks = vec![from, to];
        for (i, point) in self.points.iter().enumerate() {
            if point.beat > from && point.beat < to {
                marks.push(point.beat);
            }
            let Some(next) = self.points.get(i + 1).filter(|_| point.ramp) else {
                continue;
            };
            let mut beat = point.beat.max(from).floor() + 1.0;
            while beat < next.beat.min(to) && marks.len() < MAX_FLEX_POINTS {
                marks.push(beat);
                beat += 1.0;
            }
        }
        marks.sort_by(f64::total_cmp);
        marks.dedup_by(|a, b| (*a - *b).abs() < 1.0 / 64.0);
        marks.truncate(MAX_FLEX_POINTS);
        marks
    }
}

/// What the region's file is now.
#[derive(Clone, Default)]
struct Made {
    /// What it was made for (see [`LoopLink::fingerprint`]); 0: it is the loop itself.
    fingerprint: u64,
    /// (seconds of the loop, seconds of the file); empty: the same.
    map: Arc<Vec<(f64, f64)>>,
    /// The part the region was given, and the same part of the loop. While the region still
    /// has the first, the second is exact; a trim or split is converted through `map`.
    shown: Part,
    original: Part,
}

#[derive(Clone)]
pub struct LoopLink {
    /// The loop the region was made from.
    pub original: AudioFile,
    /// Quarter notes in the whole loop; none for a one-shot, whose time is never changed.
    pub beats: Option<f64>,
    pub key: Option<LoopKey>,
    pub percussive: bool,
    made: Made,
}

/// `x` seconds on one side of `map` as seconds on the other (`back`: from the file to the
/// loop). Past the last point the last stretch goes on.
fn along(map: &[(f64, f64)], x: f64, back: bool) -> f64 {
    let side = |&(a, b): &(f64, f64)| if back { (b, a) } else { (a, b) };
    let Some(end) = map.len().checked_sub(1).filter(|&n| n > 0) else {
        return x;
    };
    let i = map.partition_point(|p| side(p).0 <= x).clamp(1, end);
    let ((x0, y0), (x1, y1)) = (side(&map[i - 1]), side(&map[i]));
    if x1 - x0 <= 0.0 {
        return y0;
    }
    (y0 + (x - x0) * (y1 - y0) / (x1 - x0)).max(0.0)
}

/// `part` of a file of `from_rate` frames a second as a part of one of `to_rate`, its ends
/// moved through `map`.
fn convert(part: Part, from_rate: u32, to_rate: u32, map: &[(f64, f64)], back: bool) -> Part {
    let frame = |f: u64| {
        let secs = f as f64 / f64::from(from_rate.max(1));
        (along(map, secs, back) * f64::from(to_rate)).round() as u64
    };
    let start = frame(part.0);
    let len = part.1.map(|len| frame(part.0 + len).saturating_sub(start));
    (start, len)
}

impl LoopLink {
    /// The link of a region to the loop `original` with `tags`; `None` when there is nothing
    /// to follow (no tempo, and no key that moves).
    pub fn from_tags(original: AudioFile, tags: &LoopTags) -> Option<Self> {
        let beats = tags
            .tempo
            .map(|bpm| f64::from(bpm) * original.duration_secs() / 60.0);
        let key = LoopKey::from_tags(tags);
        Self::loaded(original, beats, key, super::adapt::is_percussive(tags))
    }

    /// The link of a region that has just been opened from a project: it plays the loop
    /// itself until the copy for the project is made.
    pub fn loaded(
        original: AudioFile,
        beats: Option<f64>,
        key: Option<LoopKey>,
        percussive: bool,
    ) -> Option<Self> {
        let beats = beats.filter(|b| b.is_finite() && *b > 0.0 && *b <= MAX_BEATS);
        (beats.is_some() || key.is_some()).then(|| Self {
            original,
            beats,
            key,
            percussive,
            made: Made::default(),
        })
    }

    /// The part of the loop that region `a` plays.
    pub fn original_part(&self, a: &AudioRegion) -> Part {
        let part = (a.start_frame, a.len_frames);
        if part == self.made.shown {
            return self.made.original;
        }
        let (start, len) = convert(
            part,
            a.file.sample_rate,
            self.original.sample_rate,
            &self.made.map,
            true,
        );
        let start = start.min(self.original.frames);
        (start, len.map(|l| l.min(self.original.frames - start)))
    }

    /// What the copy has to do for a region that starts at `start` (quarter notes) and plays
    /// the loop from frame `from` on, moved `transpose` semitones by hand.
    pub fn change(&self, timeline: &Timeline, start: f64, from: u64, transpose: i32) -> Change {
        let duration = self.original.duration_secs();
        let mut map = Vec::new();
        if let Some(beats) = self.beats.filter(|_| duration > 0.0) {
            let per_second = beats / duration;
            let skipped = from as f64 / f64::from(self.original.sample_rate.max(1));
            let anchor = (start - skipped * per_second).max(0.0);
            let zero = timeline.map.seconds_at(anchor);
            map = timeline
                .marks(anchor, anchor + beats)
                .into_iter()
                .map(|beat| {
                    (
                        (beat - anchor) / per_second,
                        timeline.map.seconds_at(beat) - zero,
                    )
                })
                .collect();
            let ratio = map.last().map_or(1.0, |&(_, d)| d / duration);
            if !RATIO_RANGE.contains(&ratio) {
                map.clear();
            }
        }
        let key = self.key.map_or(0, |k| k.shift_to(timeline.key));
        Change {
            map,
            semitones: (key + transpose).clamp(-MAX_SEMITONES, MAX_SEMITONES),
            percussive: self.percussive,
        }
    }

    /// A number for the copy `change` makes of this loop.
    pub fn fingerprint(&self, change: &Change) -> u64 {
        let mut hash = std::collections::hash_map::DefaultHasher::new();
        self.original.path.hash(&mut hash);
        self.original.frames.hash(&mut hash);
        change.hash_into(&mut hash);
        hash.finish().max(1)
    }

    /// Whether the region's file is the copy with this [`fingerprint`](Self::fingerprint).
    pub fn has_made(&self, fingerprint: u64) -> bool {
        self.made.fingerprint == fingerprint
    }

    /// Puts the copy `file`, made as `change` says, into region `a` of this link: the region
    /// keeps the same part of the loop.
    pub fn adopt(a: &mut AudioRegion, file: AudioRegion, change: &Change) {
        let Some(mut link) = a.follow.take() else {
            return;
        };
        let original = link.original_part(a);
        let map = Arc::new(change.map.clone());
        let shown = convert(
            original,
            link.original.sample_rate,
            file.file.sample_rate,
            &map,
            false,
        );
        link.made = Made {
            fingerprint: link.fingerprint(change),
            map,
            shown,
            original,
        };
        *a = AudioRegion {
            start_frame: shown.0,
            len_frames: shown.1,
            follow: Some(link),
            ..file
        };
    }

    /// The link for a new region of the copy of `file` made for `change` (the whole loop).
    pub fn placed(mut self, change: &Change) -> Self {
        self.made = Made {
            fingerprint: self.fingerprint(change),
            map: Arc::new(change.map.clone()),
            shown: (0, None),
            original: (0, None),
        };
        self
    }
}

/// What a project file keeps for region audio `a`: the loop, and the part of it played.
/// Without a link, the region's own file and part.
pub fn saved(a: &AudioRegion) -> (&AudioFile, u64, Option<u64>) {
    match &a.follow {
        Some(link) => {
            let (start, len) = link.original_part(a);
            (&link.original, start, len)
        }
        None => (&a.file, a.start_frame, a.len_frames),
    }
}
