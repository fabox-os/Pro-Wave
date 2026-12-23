//! Groove Track: the template made from a track's notes or hits, and the other regions moved
//! to it.
use crate::model::{Project, TrackKind};
use prowave_engine::NoteEvent;
use std::sync::Arc;

/// How far from a sixteenth a hit or note may be and still belong to it, in beats.
pub const NEAR: f64 = 0.1;

/// The most sixteenths a groove has (a bar of 32 quarter notes).
pub const MAX_SLOTS: usize = 128;

/// A groove: how far (beats) from each sixteenth of a bar the hits sit.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Template {
    pub slots: Vec<f64>,
    /// The velocity and length (beats) at each sixteenth, when the groove was taken from
    /// notes; 0 where it has none, empty for a groove taken from audio.
    pub vels: Vec<f64>,
    pub lens: Vec<f64>,
}

impl Template {
    /// The distance from the grid the groove has at the sixteenth `grid` (beats).
    fn offset(&self, grid: f64) -> f64 {
        self.slot(grid).map_or(0.0, |i| self.slots[i])
    }

    /// Which of the groove's sixteenths `grid` (beats) falls on.
    pub fn slot(&self, grid: f64) -> Option<usize> {
        let n = self.slots.len() as i64;
        (n > 0).then(|| ((grid * 4.0).round() as i64).rem_euclid(n) as usize)
    }

    /// Where the groove puts something played at `beat`: its nearest sixteenth, moved as the
    /// groove moves that one.
    pub fn quantize(&self, beat: f64) -> f64 {
        let grid = (beat * 4.0).round() / 4.0;
        (grid + self.offset(grid)).max(0.0)
    }

    /// A number that changes with the groove.
    pub fn fingerprint(&self) -> u64 {
        self.slots
            .iter()
            .fold(0xcbf2_9ce4_8422_2325u64, |h, x| {
                (h ^ x.to_bits()).wrapping_mul(0x0000_0100_0000_01b3)
            })
            .max(1)
    }
}

/// A groove saved in the project (Logic: Make Groove Template).
#[derive(Clone, Debug, PartialEq)]
pub struct Saved {
    pub name: String,
    pub template: Template,
}

/// Makes `t` the groove track (or no track, with `None`).
pub fn set_groove_track(p: &mut Project, t: Option<usize>) {
    for (i, track) in p.tracks.iter_mut().enumerate() {
        track.params.groove = Some(i) == t;
        if Some(i) == t {
            track.params.follow_groove = false;
        }
    }
    p.groove_onsets = Arc::new(Vec::new());
    p.groove_key = 0;
    p.song_rev += 1;
}

/// The groove track's index.
pub fn groove_track(p: &Project) -> Option<usize> {
    p.tracks.iter().position(|t| t.params.groove)
}

/// Where the groove track plays its hits, in beats from the song's start.
pub fn groove_hits(p: &Project) -> Vec<f64> {
    let Some(i) = groove_track(p) else {
        return Vec::new();
    };
    let t = &p.tracks[i];
    if t.kind == TrackKind::Audio {
        return p.groove_onsets.to_vec();
    }
    t.regions
        .iter()
        .filter(|r| !r.params.mute)
        .flat_map(|r| {
            let origin = p.region_start_beats(r);
            r.notes.iter().map(move |n| origin + f64::from(n.start))
        })
        .collect()
}

/// The groove of the groove track, if there is one with hits.
pub fn template(p: &Project) -> Option<Template> {
    template_of(&groove_hits(p), p.bar_len(0))
}

/// The average distance of `hits` (beats from a bar line) from each sixteenth of a bar of
/// `bar` quarter notes. A sixteenth with no hits near it takes the average of the same
/// sixteenth of the other beats, else it keeps the grid.
pub fn template_of(hits: &[f64], bar: f64) -> Option<Template> {
    let n = if bar.is_finite() {
        ((bar * 4.0).round() as usize).clamp(4, MAX_SLOTS)
    } else {
        16
    };
    let mut sum = vec![0.0f64; n];
    let mut count = vec![0usize; n];
    let (mut beat_sum, mut beat_count) = ([0.0f64; 4], [0usize; 4]);
    for x in hits.iter().filter(|x| x.is_finite()) {
        let grid = (x * 4.0).round() / 4.0;
        let d = x - grid;
        if d.abs() <= NEAR {
            let k = (grid * 4.0).round() as i64;
            let slot = k.rem_euclid(n as i64) as usize;
            sum[slot] += d;
            count[slot] += 1;
            beat_sum[k.rem_euclid(4) as usize] += d;
            beat_count[k.rem_euclid(4) as usize] += 1;
        }
    }
    if count.iter().all(|c| *c == 0) {
        return None;
    }
    let slots = (0..n)
        .map(|i| {
            if count[i] > 0 {
                sum[i] / count[i] as f64
            } else {
                beat_sum[i % 4] / beat_count[i % 4].max(1) as f64
            }
        })
        .collect();
    Some(Template {
        slots,
        ..Default::default()
    })
}

/// Moves notes near a sixteenth to the groove's place for it.
pub fn apply(notes: &mut [NoteEvent], groove: &Template) {
    for n in notes {
        let grid = (n.start_beat * 4.0).round() / 4.0;
        let d = n.start_beat - grid;
        if d.abs() > NEAR {
            continue;
        }
        let shift = groove.offset(grid) - d;
        // Never before the song's start, and a note keeps its length.
        let shift = shift.max(-n.start_beat);
        n.start_beat += shift;
        n.end_beat += shift;
    }
}
