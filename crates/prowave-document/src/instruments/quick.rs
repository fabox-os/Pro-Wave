//! The Quick Sampler's settings (Logic: Quick Sampler): one sound, played as a Classic
//! instrument, a One Shot or cut into Slices, trimmed, looped or reversed. It turns into a
//! [`Mapping`] for the engine.

use std::path::PathBuf;

use prowave_engine::sampler::LoopMode;

use super::mapping::{Mapping, ZoneDef};

/// The most slices one sound is cut into (a slice for every key up from the first).
pub const MAX_SLICES: usize = 64;

/// How the sound is played.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum QuickMode {
    /// Across the keyboard, pitched, for as long as the key is held.
    #[default]
    Classic,
    /// The whole sound once, however short the key is.
    OneShot,
    /// Cut into pieces, one on each key from the first slice key up.
    Slice,
}

impl QuickMode {
    pub const ALL: [QuickMode; 3] = [QuickMode::Classic, QuickMode::OneShot, QuickMode::Slice];

    pub fn name(self) -> &'static str {
        match self {
            QuickMode::Classic => "Classic",
            QuickMode::OneShot => "One Shot",
            QuickMode::Slice => "Slice",
        }
    }

    pub fn from_name(name: &str) -> Option<QuickMode> {
        QuickMode::ALL.into_iter().find(|m| m.name() == name)
    }
}

/// A Quick Sampler. Positions are frames of the file; an end of 0 is the end of the file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QuickDef {
    pub path: PathBuf,
    pub mode: QuickMode,
    /// The trimmed part that plays.
    pub start: u32,
    pub end: u32,
    /// The key the sound plays at its own pitch.
    pub root: u8,
    pub looped: bool,
    pub loop_start: u32,
    pub loop_end: u32,
    pub reverse: bool,
    /// Where each slice starts, in order.
    pub slices: Vec<u32>,
    /// The key of the first slice.
    pub slice_key: u8,
}

impl QuickDef {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self {
            path: path.into(),
            mode: QuickMode::Classic,
            start: 0,
            end: 0,
            root: 60,
            looped: false,
            loop_start: 0,
            loop_end: 0,
            reverse: false,
            slices: Vec::new(),
            slice_key: 36,
        }
    }

    /// The slice starts inside the trimmed part, in order, the first at its start.
    pub fn slice_points(&self) -> Vec<u32> {
        let end = if self.end == 0 { u32::MAX } else { self.end };
        let mut points: Vec<u32> = self
            .slices
            .iter()
            .copied()
            .filter(|&s| s > self.start && s < end)
            .collect();
        points.push(self.start);
        points.sort_unstable();
        points.dedup();
        points.truncate(MAX_SLICES.min(usize::from(128 - self.slice_key.min(127))));
        points
    }

    /// The instrument it plays.
    pub fn mapping(&self) -> Mapping {
        if self.path.as_os_str().is_empty() {
            return Mapping::default();
        }
        let mut base = ZoneDef::new(self.path.clone());
        base.start = self.start;
        base.end = self.end;
        base.reverse = self.reverse;
        base.root_key = self.root.min(127);
        let zones = match self.mode {
            QuickMode::Classic | QuickMode::OneShot => {
                let mut z = base;
                if self.mode == QuickMode::OneShot {
                    z.loop_mode = LoopMode::OneShot;
                } else if self.looped {
                    z.loop_mode = LoopMode::Continuous;
                    z.loop_start = self.loop_start.max(self.start);
                    z.loop_end = self.loop_end;
                }
                vec![z]
            }
            QuickMode::Slice => {
                let points = self.slice_points();
                let first = self.slice_key.min(127);
                points
                    .iter()
                    .enumerate()
                    .map(|(i, &from)| {
                        let mut z = base.clone();
                        let key = first.saturating_add(i as u8).min(127);
                        (z.key_low, z.key_high, z.root_key) = (key, key, key);
                        z.pitch_track = false;
                        z.start = from;
                        z.end = points.get(i + 1).copied().unwrap_or(self.end);
                        z.loop_mode = LoopMode::OneShot;
                        z
                    })
                    .collect()
            }
        };
        Mapping {
            zones,
            ..Mapping::default()
        }
    }
}

/// Where the hits of `frames[start..end]` begin, from the same onset detection Flex Time uses.
/// `sensitivity` from 0 (only the strongest hits) to 1 (every hit found).
pub fn slice_at_transients(
    frames: &[[f32; 2]],
    sample_rate: u32,
    start: u32,
    end: u32,
    sensitivity: f32,
) -> Vec<u32> {
    let end = if end == 0 {
        frames.len()
    } else {
        (end as usize).min(frames.len())
    };
    let start = (start as usize).min(end);
    let mut analyzer = prowave_engine::Analyzer::new(sample_rate);
    for f in &frames[start..end] {
        analyzer.push((f[0] + f[1]) * 0.5);
    }
    let analysis = analyzer.finish();
    let rate = prowave_engine::STRENGTH_RATE;
    let strength = |t: f64| {
        let at = (t * rate).round() as usize;
        let to = (at + 3).min(analysis.strength.len());
        analysis.strength[at.saturating_sub(2).min(to)..to]
            .iter()
            .fold(0.0f32, |m, v| m.max(*v))
    };
    let strongest = analysis
        .onsets
        .iter()
        .fold(0.0f32, |m, &t| m.max(strength(t)));
    let floor = strongest * (1.0 - sensitivity.clamp(0.0, 1.0)) * 0.95;
    analysis
        .onsets
        .iter()
        .filter(|&&t| strength(t) >= floor)
        .map(|&t| start as u32 + (t * f64::from(sample_rate)) as u32)
        .filter(|&f| f > start as u32 && (f as usize) < end)
        .take(MAX_SLICES - 1)
        .collect()
}

/// Cuts `start..end` every `beats` quarter notes at `bpm`.
pub fn slice_at_beats(sample_rate: u32, start: u32, end: u32, bpm: f64, beats: f64) -> Vec<u32> {
    let step = f64::from(sample_rate) * beats * 60.0 / bpm;
    if !step.is_finite() || step < 16.0 {
        return Vec::new();
    }
    (1..MAX_SLICES)
        .map(|i| f64::from(start) + step * i as f64)
        .take_while(|&f| f < f64::from(end) - step * 0.05)
        .map(|f| f.round() as u32)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_three_modes_make_their_zones() {
        let mut q = QuickDef::new("a.wav");
        (q.start, q.end, q.looped, q.loop_start) = (100, 1000, true, 10);
        let z = &q.mapping().zones;
        assert_eq!(z.len(), 1);
        assert_eq!((z[0].start, z[0].end, z[0].loop_start), (100, 1000, 100));
        assert_eq!(z[0].loop_mode, LoopMode::Continuous);
        q.mode = QuickMode::OneShot;
        assert_eq!(q.mapping().zones[0].loop_mode, LoopMode::OneShot);
        q.mode = QuickMode::Slice;
        q.slices = vec![500, 50, 700, 2000, 500];
        let z = q.mapping().zones;
        let parts: Vec<_> = z.iter().map(|z| (z.key_low, z.start, z.end)).collect();
        assert_eq!(parts, [(36, 100, 500), (37, 500, 700), (38, 700, 1000)]);
        assert!(z.iter().all(|z| !z.pitch_track));
        q.slice_key = 127;
        assert_eq!(q.mapping().zones.len(), 1, "no keys past the top");
        for m in QuickMode::ALL {
            assert_eq!(QuickMode::from_name(m.name()), Some(m));
        }
    }

    #[test]
    fn slices_fall_on_the_hits_and_on_the_beats() {
        let sr = 48_000u32;
        let mut frames = vec![[0.0f32; 2]; 96_000];
        // Three loud hits and a quiet one.
        for (at, level) in [
            (4_800usize, 0.9f32),
            (24_000, 0.8),
            (48_000, 0.85),
            (72_000, 0.03),
        ] {
            for i in 0..4_000 {
                let v = level * (-(i as f32) / 800.0).exp() * ((i as f32) * 1.3).sin();
                frames[at + i] = [v, v];
            }
        }
        let near = |found: &[u32], want: &[u32]| {
            found.len() == want.len() && found.iter().zip(want).all(|(a, b)| a.abs_diff(*b) < 480)
        };
        let all = slice_at_transients(&frames, sr, 0, 0, 1.0);
        assert!(near(&all, &[4_800, 24_000, 48_000, 72_000]), "{all:?}");
        let loud = slice_at_transients(&frames, sr, 0, 0, 0.3);
        assert!(near(&loud, &[4_800, 24_000, 48_000]), "{loud:?}");
        let part = slice_at_transients(&frames, sr, 20_000, 60_000, 1.0);
        assert!(near(&part, &[24_000, 48_000]), "{part:?}");
        // 120 bpm: a beat is half a second.
        assert_eq!(
            slice_at_beats(sr, 0, 96_000, 120.0, 1.0),
            [24_000, 48_000, 72_000]
        );
        assert_eq!(
            slice_at_beats(sr, 1_000, 30_000, 120.0, 0.5),
            [13_000, 25_000]
        );
        assert!(slice_at_beats(sr, 0, 96_000, f64::NAN, 1.0).is_empty());
        assert!(slice_at_beats(sr, 0, u32::MAX, 120.0, 0.0001).is_empty());
        assert_eq!(
            slice_at_beats(sr, 0, u32::MAX, 120.0, 0.25).len(),
            MAX_SLICES - 1
        );
    }
}
